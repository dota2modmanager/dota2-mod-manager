//! What the app sees of the game after Play: whether Dota is open (`dota_is_running`), asked of the
//! system every few seconds and told to the window when it changes, and whether it closed seconds
//! after Play, with the mods that are new since it last ran normally.
//!
//! While the game runs it holds its paks and gameinfo open, so the channels that write the game
//! folder answer "close Dota first" from the answer kept here. The TypeScript owned the timers;
//! here the watch says how long to wait before asking again (`wait_ms`), and the shell asks.

use std::process::Command;

use serde_json::{json, Value};

/// Whether the Dota client is running on this machine right now. Windows filters a process table
/// by image name; elsewhere the name is matched exactly (`pgrep -f` would also match the Steam
/// command line that mentions the game). A missing tool answers "not running".
pub fn dota_is_running() -> bool {
    // every toggle and pick asks this first: the process table read in place takes a millisecond,
    // starting tasklist.exe took 220-280 ms, which was most of a toggle
    #[cfg(windows)]
    if let Some(open) = windows_process_named("dota2.exe") {
        return open;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let out = Command::new("tasklist")
            .args(["/FI", "IMAGENAME eq dota2.exe", "/NH"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        match out {
            Ok(o) => o.status.success() && String::from_utf8_lossy(&o.stdout).to_lowercase().contains("dota2.exe"),
            Err(_) => false,
        }
    }
    // macOS answers with the same call: the client is game/bin/osx64/dota2.app, whose process is
    // named dota2, so one -x match serves both platforms.
    #[cfg(not(windows))]
    {
        process_named("dota2")
    }
}

/// What the Dota client is called in the process table: the same name `dota_is_running` looks for.
#[cfg(windows)]
pub const DOTA_PROCESS: &str = "dota2.exe";
#[cfg(not(windows))]
pub const DOTA_PROCESS: &str = "dota2";

/// The program and arguments that ask the process called `name` to close, or with `force` end it.
/// Windows: `taskkill` without /F asks the program's windows to close, as their close button does.
/// Elsewhere: `pkill` sends SIGTERM, or with `force` SIGKILL, to the processes of exactly that name
/// (`-x` and never `-f`, as in `process_named`).
pub fn close_command(windows: bool, name: &str, force: bool) -> (&'static str, Vec<String>) {
    let strings = |args: &[&str]| args.iter().map(|a| (*a).to_string()).collect::<Vec<_>>();
    match (windows, force) {
        (true, false) => ("taskkill", strings(&["/IM", name])),
        (true, true) => ("taskkill", strings(&["/F", "/IM", name])),
        (false, false) => ("pkill", strings(&["-TERM", "-x", name])),
        (false, true) => ("pkill", strings(&["-KILL", "-x", name])),
    }
}

/// Ask the process called `name` to close, or with `force` end it: Ok when the system found one and
/// signalled it, which is not the same as it being gone (the caller watches for that).
pub fn close_process(name: &str, force: bool) -> Result<(), String> {
    let (program, args) = close_command(cfg!(windows), name, force);
    let mut cmd = Command::new(program);
    cmd.args(&args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    // from an AppImage the host's own pkill, as the app's other launchers do (app/host_env.rs)
    #[cfg(not(windows))]
    crate::host_env::apply(&mut cmd);
    let out = cmd.output().map_err(|e| format!("{program}: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let said = String::from_utf8_lossy(if out.stderr.is_empty() { &out.stdout } else { &out.stderr });
        Err(format!("{program}: {}", said.trim()))
    }
}

/// Ask Dota to close, as its window's close button does; with `force`, end it as Task Manager
/// does. Only match mode's Restart & play closes the game (owner/owner_match.rs), and only when
/// the player presses it.
pub fn close_dota(force: bool) -> Result<(), String> {
    close_process(DOTA_PROCESS, force)
}

/// Whether a process with exactly this name runs. `-x` and never `-f`: the latter would also
/// match the Steam command line that mentions the game.
#[cfg(not(windows))]
fn process_named(name: &str) -> bool {
    match Command::new("pgrep").args(["-x", name]).output() {
        Ok(o) if o.status.success() => o.stdout.iter().any(u8::is_ascii_digit),
        _ => false,
    }
}

/// Whether a process with this image name runs, from a snapshot of the process table; None when
/// no snapshot could be taken, and tasklist answers instead.
#[cfg(windows)]
fn windows_process_named(name: &str) -> Option<bool> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    // SAFETY: the snapshot handle is checked and closed; the entry is a plain struct whose size
    // field is set before the first call, as the API asks
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return None;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = false;
        let mut ok = Process32FirstW(snap, &mut e) != 0;
        while ok {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            if String::from_utf16_lossy(&e.szExeFile[..len]).eq_ignore_ascii_case(name) {
                found = true;
                break;
            }
            ok = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
        Some(found)
    }
}

/// How often to ask while the game is closed, and while it is open.
pub const EVERY_MS: u64 = 5000;
pub const OPEN_MS: u64 = 1000;

/// The game watch: the last answer, and whether the window has heard it.
#[derive(Debug, Default)]
pub struct GameWatch {
    now: bool,
    told: bool,
    pub every_ms: Option<u64>,
    pub open_ms: Option<u64>,
}

impl GameWatch {
    /// The last answer. An answer of "open" is worth asking again at once (the shell does).
    pub fn running(&self) -> bool {
        self.now
    }

    /// A page loaded afresh has not heard the answer yet.
    pub fn start(&mut self) {
        self.told = false;
    }

    /// The system's answer taken in: Some(answer) when the window is to be told.
    pub fn observe(&mut self, next: bool) -> Option<bool> {
        if next != self.now || !self.told {
            self.now = next;
            self.told = true;
            return Some(next);
        }
        None
    }

    /// How long to wait before asking again.
    pub fn wait_ms(&self) -> u64 {
        if self.now {
            self.open_ms.unwrap_or(OPEN_MS)
        } else {
            self.every_ms.unwrap_or(EVERY_MS)
        }
    }
}

/// A run shorter than this after Play is a crash, not a game.
pub const QUICK_MS: f64 = 60_000.0;
/// Steam can take this long to start the game after Play; a start later than that was not ours.
pub const LAUNCH_WINDOW_MS: f64 = 5.0 * 60_000.0;

/// Dota closing seconds after Play. Only a launch from the app's Play button counts; a session of
/// a minute or more is a normal one, whoever started it. Nothing is switched off on its own.
#[derive(Debug)]
pub struct CrashWatch {
    launched_at: Option<f64>,
    started_at: Option<f64>,
    from_play: bool,
    pub quick_ms: f64,
    pub launch_window_ms: f64,
}

impl Default for CrashWatch {
    fn default() -> Self {
        CrashWatch {
            launched_at: None,
            started_at: None,
            from_play: false,
            quick_ms: QUICK_MS,
            launch_window_ms: LAUNCH_WINDOW_MS,
        }
    }
}

/// Mods switched on and installed after the last normal session (`since`, ms).
pub fn suspects(since: Option<f64>, mods: &[Value]) -> Vec<Value> {
    let Some(since) = since.filter(|s| *s != 0.0 && !s.is_nan()) else { return vec![] };
    mods.iter()
        .filter(|m| {
            let at = m.get("installedAt").map(crate::js::to_number).filter(|n| *n != 0.0 && !n.is_nan()).unwrap_or(0.0);
            m.get("enabled") != Some(&Value::Bool(false)) && at > since
        })
        .map(|m| json!({ "id": m.get("id").cloned().unwrap_or(Value::Null), "name": m.get("name").cloned().unwrap_or(Value::Null) }))
        .collect()
}

impl CrashWatch {
    /// Play was pressed.
    pub fn launched(&mut self, now: f64) {
        self.launched_at = Some(now);
    }

    /// The app is about to close Dota itself (match mode's Restart & play): this run is over by
    /// choice, so a close within the minute is not a crash, and no suspect is named for it. The next
    /// Play arms the watch again for the Dota it starts.
    pub fn expected_close(&mut self) {
        self.from_play = false;
    }

    /// The game watch's answer changed. A normal session sets `last_good` to now (the caller
    /// keeps it, settings `lastGoodGameAt`); a quick exit after Play comes back as what to tell.
    pub fn running(&mut self, open: bool, now: f64, last_good: &mut Option<f64>, mods: &[Value]) -> Option<Value> {
        if open {
            self.started_at = Some(now);
            self.from_play = self.launched_at.is_some_and(|l| now - l <= self.launch_window_ms);
            self.launched_at = None;
            return None;
        }
        let started = self.started_at.take()?;
        let ran = now - started;
        if ran >= self.quick_ms {
            *last_good = Some(now);
            return None;
        }
        self.from_play
            .then(|| json!({ "seconds": crate::js::json_number(crate::js::round(ran / 1000.0)), "suspects": suspects(*last_good, mods) }))
    }
}

/// Both watches over one process check: what the window is told for one
/// answer of the system, as (channel, value) pairs, and the log line for a quick exit.
pub fn tell(
    game: &mut GameWatch,
    crash: &mut CrashWatch,
    next: bool,
    now: f64,
    last_good: &mut Option<f64>,
    mods: &[Value],
    diag: &mut dyn FnMut(String),
) -> Vec<(&'static str, Value)> {
    let Some(running) = game.observe(next) else { return vec![] };
    let mut out = vec![("game:running", json!(running))];
    if let Some(exit) = crash.running(running, now, last_good, mods) {
        let n = exit["suspects"].as_array().map_or(0, Vec::len);
        diag(format!("Dota closed {}s after Play; new since the last game: {n}", crate::js::string(&exit["seconds"])));
        out.push(("game:quickExit", exit));
    }
    out
}

#[cfg(test)]
mod close_tests {
    use super::*;

    fn quick_exit(close_expected: bool) -> bool {
        let mut w = CrashWatch::default();
        let mut last_good = None;
        w.launched(0.0);
        assert!(w.running(true, 1_000.0, &mut last_good, &[]).is_none());
        if close_expected {
            w.expected_close();
        }
        w.running(false, 20_000.0, &mut last_good, &[]).is_some()
    }

    #[test]
    fn a_close_the_app_asked_for_is_not_a_crash_and_the_next_play_is_watched_again() {
        assert!(quick_exit(false), "a close 19 s after Play is a quick exit");
        assert!(!quick_exit(true), "the same close, asked for by Restart & play, is not");
        let mut w = CrashWatch::default();
        let mut last_good = None;
        w.launched(0.0);
        w.running(true, 1_000.0, &mut last_good, &[]);
        w.expected_close();
        assert!(w.running(false, 20_000.0, &mut last_good, &[]).is_none());
        // Restart & play's own Play: the Dota it starts is a launch from Play like any other
        w.launched(25_000.0);
        assert!(w.running(true, 26_000.0, &mut last_good, &[]).is_none());
        assert!(w.running(false, 40_000.0, &mut last_good, &[]).is_some());
    }

    #[test]
    fn each_system_asks_politely_and_ends_only_when_told_to() {
        let args = |windows, name, force| close_command(windows, name, force);
        assert_eq!(args(true, "dota2.exe", false), ("taskkill", vec!["/IM".to_string(), "dota2.exe".to_string()]));
        assert_eq!(
            args(true, "dota2.exe", true),
            ("taskkill", vec!["/F".to_string(), "/IM".to_string(), "dota2.exe".to_string()])
        );
        assert_eq!(
            args(false, "dota2", false),
            ("pkill", vec!["-TERM".to_string(), "-x".to_string(), "dota2".to_string()])
        );
        assert_eq!(
            args(false, "dota2", true),
            ("pkill", vec!["-KILL".to_string(), "-x".to_string(), "dota2".to_string()])
        );
        // never `-f`: it would also match the Steam command line that names the game
        assert!(!args(false, "dota2", false).1.contains(&"-f".to_string()));
        assert_eq!(DOTA_PROCESS, if cfg!(windows) { "dota2.exe" } else { "dota2" });
    }

    #[test]
    fn closing_what_is_not_running_is_an_error_and_touches_nothing() {
        assert!(close_process("mm-no-such-process", false).is_err());
        assert!(close_process("mm-no-such-process", true).is_err());
    }
}

/// The close against a real process of a name of its own: not a system program under its own name,
/// since ending those would take out whatever else runs under it.
#[cfg(all(test, windows))]
mod close_windows {
    use super::*;
    use std::os::windows::process::CommandExt;

    #[test]
    fn a_program_is_ended_by_its_image_name() {
        let ping = std::path::PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()))
            .join("System32")
            .join("ping.exe");
        let name = format!("mm-standin-{}.exe", uuid::Uuid::new_v4().simple());
        let copy = std::env::temp_dir().join(&name);
        std::fs::copy(&ping, &copy).unwrap();
        let mut child =
            Command::new(&copy).args(["-n", "60", "127.0.0.1"]).creation_flags(0x0800_0000).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(400));
        assert_eq!(windows_process_named(&name), Some(true), "the stand-in runs under its own name");
        // a console program has no window to ask, so it is ended outright, the way Force close does
        close_process(&name, true).unwrap();
        let status = child.wait().unwrap();
        assert!(!status.success(), "it was ended, not finished");
        assert_eq!(windows_process_named(&name), Some(false));
        let _ = std::fs::remove_file(copy);
    }
}

#[cfg(all(test, target_os = "linux"))]
mod close_linux {
    use super::*;

    /// A link to `sleep` named for this test: the process takes the name it was started under,
    /// which `pkill -x` matches (15 characters, the longest name the system keeps). macOS kills a
    /// system program started from a copy or a link, so only Linux runs this.
    #[test]
    fn a_program_is_asked_to_close_by_its_name_and_ended_by_force() {
        let Some(sleep) = ["/bin/sleep", "/usr/bin/sleep"].into_iter().find(|p| std::path::Path::new(p).exists())
        else {
            return;
        };
        // a bare container has no procps, and then there is no `pkill` to try
        if Command::new("pkill").arg("--version").output().is_err() {
            return;
        }
        for force in [false, true] {
            let name = format!("mm-so-{}", &uuid::Uuid::new_v4().simple().to_string()[..9]);
            let link = std::env::temp_dir().join(&name);
            std::os::unix::fs::symlink(sleep, &link).unwrap();
            let Ok(mut child) = Command::new(&link).arg("60").spawn() else { continue };
            std::thread::sleep(std::time::Duration::from_millis(300));
            if !process_named(&name) {
                // a system whose `sleep` answers to its own name only (busybox): nothing to prove here
                let _ = child.kill();
                let _ = std::fs::remove_file(&link);
                continue;
            }
            close_process(&name, force).unwrap();
            let status = child.wait().unwrap();
            assert!(!status.success(), "it was ended by a signal, not finished (force: {force})");
            assert!(!process_named(&name));
            let _ = std::fs::remove_file(&link);
        }
    }
}

#[cfg(all(test, windows))]
mod process_table {
    use super::windows_process_named;

    #[test]
    fn finds_this_test_and_not_a_made_up_name() {
        let me = std::env::current_exe().unwrap();
        let name = me.file_name().unwrap().to_string_lossy().to_uppercase();
        assert_eq!(windows_process_named(&name), Some(true));
        assert_eq!(windows_process_named("no-such-process-mm.exe"), Some(false));
    }

    #[test]
    fn says_what_tasklist_says() {
        // the answer the snapshot replaced, for a process every Windows session runs
        let out =
            std::process::Command::new("tasklist").args(["/FI", "IMAGENAME eq explorer.exe", "/NH"]).output().unwrap();
        let listed = String::from_utf8_lossy(&out.stdout).to_lowercase().contains("explorer.exe");
        assert_eq!(windows_process_named("explorer.exe"), Some(listed));
    }
}

#[cfg(all(test, unix))]
mod process_table_unix {
    use super::process_named;

    /// A copy of a system binary renamed to dota2 is killed on a Mac before it can be looked for,
    /// so the name under test is a program that is really running: what is proved is that the
    /// lookup finds a live process by the exact name both unix clients run under.
    #[test]
    fn a_running_program_is_found_by_its_name_and_a_made_up_one_is_not() {
        let mut child = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let found = process_named("sleep");
        let absent = process_named("no-such-process-mm");
        let _ = child.kill();
        let _ = child.wait();
        assert!(found, "pgrep -x finds a running process by its name");
        assert!(!absent, "and answers no for one that is not there");
    }
}
