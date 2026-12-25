//! Cleanup guard and Ctrl+C handling for dota-bench.
//!
//! Every file put into the game folder (the mod VPK and any `--schema` table) and any spawned
//! Dota or recorder process is owned by `BenchGuard`. On normal exit, error, or panic, `Drop`
//! restores the game folder. On Windows, `SetConsoleCtrlHandler` catches Ctrl+C / Ctrl+Break /
//! console close: the first Ctrl+C flips `INTERRUPTED` so the main thread unwinds cleanly through
//! `Drop` (waiting for Dota to close and copying `console.log`); a second Ctrl+C or a console
//! close runs immediate cleanup directly before the process exits.

use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Once};
use std::thread;
use std::time::{Duration, Instant};

use super::schema::{ModPlacement, SchemaPlacement};
use crate::Out;

static INTERRUPTED: AtomicBool = AtomicBool::new(false);
static CTRL_C_COUNT: AtomicUsize = AtomicUsize::new(0);
static ACTIVE_GUARD: Mutex<Option<Arc<Mutex<CleanupState>>>> = Mutex::new(None);
static REGISTER_ONCE: Once = Once::new();

pub struct RecorderHandle {
    pub stop_file: PathBuf,
    pub child: Child,
}

#[derive(Default)]
pub struct CleanupState {
    pub dota: Option<(PathBuf, PathBuf)>,
    pub placed: Option<ModPlacement>,
    pub schema: Option<SchemaPlacement>,
    pub recorder: Option<RecorderHandle>,
}

impl CleanupState {
    /// Restore everything owned by the bench. Idempotent: each field is taken once.
    /// `out` is None in the emergency Ctrl+C/close handler so it never contends on stdout's lock.
    /// Whatever could not be put back is the error, and the rest is still put back.
    pub fn cleanup(&mut self, wait_for_dota: bool, mut out: Option<Out>) -> Result<(), String> {
        if let Some(mut rec) = self.recorder.take() {
            let _ = fs::write(&rec.stop_file, b"");
            if wait_for_dota {
                let _ = rec.child.wait();
            } else {
                let _ = rec.child.kill();
                let _ = rec.child.wait();
            }
        }
        if let Some((log, out_log)) = self.dota.take() {
            // in a hurry Dota is ended, not asked: its files cannot be taken out while it runs, and
            // Windows gives a closing console about five seconds
            let how: &[&str] = if wait_for_dota { &["/IM", "dota2.exe"] } else { &["/F", "/IM", "dota2.exe"] };
            let _ = Command::new("taskkill")
                .args(how)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            if wait_for_dota {
                let end = Instant::now() + Duration::from_secs(60);
                while Instant::now() < end && dota_running() {
                    thread::sleep(Duration::from_millis(1500));
                }
            }
            let _ = fs::copy(&log, &out_log);
        }
        let mut left = Vec::new();
        let mut done = |what: &str, result: Result<(), String>| match (result, out.as_mut()) {
            (Ok(()), Some(w)) => {
                let _ = writeln!(w, "bench: {what} taken out");
                let _ = w.flush();
            }
            (Ok(()), None) => {}
            (Err(e), _) => left.push(e),
        };
        if let Some(placed) = self.placed.take() {
            done("mod", placed.unplace());
        }
        if let Some(schema) = self.schema.take() {
            done("item table", schema.unplace());
        }
        if left.is_empty() {
            Ok(())
        } else {
            Err(format!("bench: {}", left.join("; ")))
        }
    }
}

/// Owns the bench's game-folder mutations and cleans them up on Drop (normal return, Err, or panic).
pub struct BenchGuard {
    state: Arc<Mutex<CleanupState>>,
    register_global: bool,
}

impl BenchGuard {
    /// Create a guard wired into the process-wide Ctrl+C handler.
    pub fn new() -> Self {
        INTERRUPTED.store(false, Ordering::SeqCst);
        CTRL_C_COUNT.store(0, Ordering::SeqCst);
        install_ctrl_handler();
        let state = Arc::new(Mutex::new(CleanupState::default()));
        *ACTIVE_GUARD.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::clone(&state));
        Self {
            state,
            register_global: true,
        }
    }

    /// Create an isolated guard for unit tests so parallel tests do not share the global slot.
    #[cfg(test)]
    pub fn isolated() -> Self {
        Self {
            state: Arc::new(Mutex::new(CleanupState::default())),
            register_global: false,
        }
    }

    fn with_state<R>(&self, f: impl FnOnce(&mut CleanupState) -> R) -> R {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut guard)
    }

    pub fn set_placed(&self, placed: ModPlacement) {
        self.with_state(|s| s.placed = Some(placed));
    }

    pub fn set_schema(&self, schema: SchemaPlacement) {
        self.with_state(|s| s.schema = Some(schema));
    }

    pub fn set_dota(&self, log: PathBuf, out_log: PathBuf) {
        self.with_state(|s| s.dota = Some((log, out_log)));
    }

    pub fn set_recorder(&self, stop_file: PathBuf, child: Child) {
        self.with_state(|s| s.recorder = Some(RecorderHandle { stop_file, child }));
    }

    pub fn take_recorder(&self) -> Option<RecorderHandle> {
        self.with_state(|s| s.recorder.take())
    }

    /// Run cleanup writing status lines to `out` (normal exit or handled error).
    pub fn finish(&self, out: Out) -> Result<(), String> {
        self.with_state(|s| s.cleanup(true, Some(out)))
    }

    /// Run cleanup immediately (as the emergency Ctrl+C / close path does), without waiting for Drop.
    #[cfg(test)]
    pub fn emergency_cleanup(&self) -> Result<(), String> {
        self.with_state(|s| s.cleanup(false, None))
    }
}

impl Drop for BenchGuard {
    fn drop(&mut self) {
        // cleaned first: a second Ctrl+C during it must find the state and wait for it
        if let Err(e) = self.with_state(|s| s.cleanup(true, None)) {
            eprintln!("{e}");
        }
        if self.register_global {
            *ACTIVE_GUARD.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
    }
}

pub fn check_interrupted() -> Result<(), String> {
    if INTERRUPTED.load(Ordering::SeqCst) {
        Err("bench: interrupted".into())
    } else {
        Ok(())
    }
}

/// Sleep in short slices so Ctrl+C wakes the main thread promptly and unwinds through `BenchGuard`.
pub fn sleep_checked(ms: u64) -> Result<(), String> {
    let end = Instant::now() + Duration::from_millis(ms);
    loop {
        check_interrupted()?;
        let now = Instant::now();
        if now >= end {
            return Ok(());
        }
        thread::sleep((end - now).min(Duration::from_millis(50)));
    }
}

/// Poll `test` every 1500 ms until it returns true or `ms` elapses (or Ctrl+C interrupts).
pub fn until(mut test: impl FnMut() -> bool, ms: u64, what: &str) -> Result<(), String> {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        check_interrupted()?;
        if test() {
            return Ok(());
        }
        sleep_checked(1500)?;
    }
    Err(format!("bench: timed out waiting for {what}"))
}

pub fn dota_running() -> bool {
    let Ok(out) = Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq dota2.exe"])
        .output()
    else {
        return false;
    };
    String::from_utf8_lossy(&out.stdout)
        .to_ascii_lowercase()
        .contains("dota2.exe")
}

#[cfg(windows)]
fn install_ctrl_handler() {
    use windows_sys::core::BOOL;
    use windows_sys::Win32::System::Console::{
        SetConsoleCtrlHandler, CTRL_BREAK_EVENT, CTRL_CLOSE_EVENT, CTRL_C_EVENT, CTRL_LOGOFF_EVENT,
        CTRL_SHUTDOWN_EVENT,
    };

    unsafe extern "system" fn handler(ctrl_type: u32) -> BOOL {
        match ctrl_type {
            CTRL_C_EVENT | CTRL_BREAK_EVENT => {
                INTERRUPTED.store(true, Ordering::SeqCst);
                let count = CTRL_C_COUNT.fetch_add(1, Ordering::SeqCst) + 1;
                if count == 1 {
                    // Let the main thread unwind cleanly through BenchGuard::drop.
                    return 1;
                }
                cleanup_active_now();
                0
            }
            CTRL_CLOSE_EVENT | CTRL_LOGOFF_EVENT | CTRL_SHUTDOWN_EVENT => {
                INTERRUPTED.store(true, Ordering::SeqCst);
                cleanup_active_now();
                0
            }
            _ => 0,
        }
    }

    REGISTER_ONCE.call_once(|| unsafe {
        SetConsoleCtrlHandler(Some(handler), 1);
    });
}

#[cfg(not(windows))]
fn install_ctrl_handler() {
    REGISTER_ONCE.call_once(|| {});
}

#[cfg(windows)]
fn cleanup_active_now() {
    let active = ACTIVE_GUARD
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    if let Some(state) = active {
        let result = state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .cleanup(false, None);
        if let Err(e) = result {
            eprintln!("{e}");
        }
    }
}
