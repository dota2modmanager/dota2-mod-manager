//! SSH deploy-key check with a temporary 0600 key file that is always removed, even on panic.

use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::dota_watch::http::HttpError;

const SSH_TIMEOUT: Duration = Duration::from_secs(30);

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Removes the temporary key directory on drop, including during stack unwinding from a panic.
struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn create_private_temp_dir() -> Result<TempDirGuard, String> {
    let base = std::env::temp_dir();
    let pid = std::process::id();
    for _ in 0..100 {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = base.join(format!("deploy-key-{pid}-{n}"));
        #[cfg(unix)]
        let created = {
            use std::os::unix::fs::DirBuilderExt;
            fs::DirBuilder::new().mode(0o700).create(&dir)
        };
        #[cfg(not(unix))]
        let created = fs::create_dir(&dir);

        match created {
            Ok(()) => return Ok(TempDirGuard(dir)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("could not create temp dir: {e}")),
        }
    }
    Err("could not create unique temp dir for deploy key".into())
}

fn write_key_file(path: &Path, private_key: &str) -> Result<(), String> {
    let mut opts = OpenOptions::new();
    opts.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts
        .open(path)
        .map_err(|e| format!("could not create deploy key file: {e}"))?;
    let content = if private_key.ends_with('\n') {
        private_key.to_string()
    } else {
        format!("{private_key}\n")
    };
    file.write_all(content.as_bytes())
        .map_err(|e| format!("could not write deploy key file: {e}"))?;
    file.sync_all().ok();
    Ok(())
}

/// Write `private_key` to a mode-0600 file inside a fresh temp directory, run `f(key_file, known_hosts)`,
/// and always delete the directory afterwards (including if `f` panics).
pub fn with_temp_key_file<T>(
    private_key: &str,
    f: impl FnOnce(&Path, &Path) -> Result<T, HttpError>,
) -> Result<T, HttpError> {
    let guard = create_private_temp_dir().map_err(HttpError::Other)?;
    let key_file = guard.0.join("key");
    let known_hosts = guard.0.join("known_hosts");
    write_key_file(&key_file, private_key).map_err(HttpError::Other)?;
    f(&key_file, &known_hosts)
}

/// Authenticate against `git@github.com` over SSH using `private_key` and return GitHub's greeting.
pub fn real_ssh(private_key: &str) -> Result<String, HttpError> {
    with_temp_key_file(private_key, |key_file, known_hosts| {
        let mut child = Command::new("ssh")
            .args([
                "-i",
                &key_file.to_string_lossy(),
                "-o",
                "IdentitiesOnly=yes",
                "-o",
                "BatchMode=yes",
                "-o",
                "StrictHostKeyChecking=accept-new",
                "-o",
                &format!("UserKnownHostsFile={}", known_hosts.display()),
                "-T",
                "git@github.com",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| HttpError::Other(format!("ssh failed to start: {e}")))?;

        let mut stdout_pipe = child.stdout.take();
        let mut stderr_pipe = child.stderr.take();
        let out_handle = std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(ref mut r) = stdout_pipe {
                let _ = r.read_to_end(&mut buf);
            }
            buf
        });
        let err_handle = std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(ref mut r) = stderr_pipe {
                let _ = r.read_to_end(&mut buf);
            }
            buf
        });

        let deadline = Instant::now() + SSH_TIMEOUT;
        let status = loop {
            match child.try_wait() {
                Ok(Some(st)) => break st,
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        let _ = out_handle.join();
                        let _ = err_handle.join();
                        return Err(HttpError::Unreachable("ssh timed out after 30s".into()));
                    }
                    std::thread::sleep(Duration::from_millis(25));
                }
                Err(e) => {
                    let _ = child.kill();
                    let _ = out_handle.join();
                    let _ = err_handle.join();
                    return Err(HttpError::Other(format!("ssh wait failed: {e}")));
                }
            }
        };

        let stdout_bytes = out_handle.join().unwrap_or_default();
        let stderr_bytes = err_handle.join().unwrap_or_default();
        if status.success() {
            Ok(String::new())
        } else {
            // GitHub greets a valid key and then closes with exit code 1, so the greeting is in stderr.
            let mut combined = String::from_utf8_lossy(&stdout_bytes).into_owned();
            combined.push_str(&String::from_utf8_lossy(&stderr_bytes));
            Ok(combined)
        }
    })
}
