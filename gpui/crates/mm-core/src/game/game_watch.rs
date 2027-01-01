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
/// does. Match mode's Restart & play closes the game (owner/owner_match.rs), and a process left
/// over without a window is ended (owner/owner_app.rs), both only when the player presses it.
pub fn close_dota(force: bool) -> Result<(), String> {
    close_process(DOTA_PROCESS, force)
}

/// Whether Dota is a process and nothing else: it closed on the screen and its process stayed, so
/// the app says "Dota is open" to somebody who sees no Dota, and every install waits for it.
/// Two people wrote that in Discord. A game that is starting has no window either for a second or
/// two, so it is asked twice. Only Windows can say whose window is whose; elsewhere the answer is no.
#[cfg(windows)]
pub fn dota_left_over() -> bool {
    let windowless = || windows_pids_named(DOTA_PROCESS).is_some_and(|pids| !pids.is_empty() && !any_window_of(&pids));
    windowless() && {
        std::thread::sleep(std::time::Duration::from_secs(4));
        windowless()
    }
}

#[cfg(not(windows))]
pub fn dota_left_over() -> bool {
    false
}

/// Whether one of these processes has a window on the screen or on the taskbar.
#[cfg(windows)]
fn any_window_of(pids: &[u32]) -> bool {
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible};

    struct Look {
        pids: Vec<u32>,
        found: bool,
    }
    unsafe extern "system" fn window(w: HWND, to: LPARAM) -> BOOL {
        let mut pid = 0u32;
        // SAFETY: `to` is the Look on the caller's stack, alive for the whole enumeration
        let look = unsafe { &mut *(to as *mut Look) };
        // SAFETY: plain questions about a window; one that is gone answers 0
        unsafe {
            if IsWindowVisible(w) != 0 {
                GetWindowThreadProcessId(w, &mut pid);
                look.found |= look.pids.contains(&pid);
            }
        }
        i32::from(!look.found)
    }
    let mut look = Look { pids: pids.to_vec(), found: false };
    // SAFETY: the callback only runs during the call, while `look` is alive
    unsafe { EnumWindows(Some(window), &mut look as *mut Look as LPARAM) };
    look.found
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

/// Whether a process with this image name runs; None when no snapshot could be taken, and tasklist
/// answers instead.
#[cfg(windows)]
fn windows_process_named(name: &str) -> Option<bool> {
    windows_pids_named(name).map(|pids| !pids.is_empty())
}

/// The processes with this image name, from a snapshot of the process table.
#[cfg(windows)]
pub(crate) fn windows_pids_named(name: &str) -> Option<Vec<u32>> {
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
        let mut found = Vec::new();
        let mut ok = Process32FirstW(snap, &mut e) != 0;
        while ok {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            if String::from_utf16_lossy(&e.szExeFile[..len]).eq_ignore_ascii_case(name) {
                found.push(e.th32ProcessID);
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

/// A run shorter than this after Play may be a crash (`left_a_dump` tells); a longer one is a game.
pub const QUICK_MS: f64 = 60_000.0;
/// A run shorter than this that left a dump fell, and did not merely trip over its own closing: a
/// trainer match is over a minute away on a slow disk, and the hunt cleared the guilty half there
/// (report 9NCEPG).
pub const LATE_MS: f64 = 3.0 * 60_000.0;
/// Steam can take this long to start the game after Play; a start later than that was not ours.
pub const LAUNCH_WINDOW_MS: f64 = 5.0 * 60_000.0;
/// Play with no Dota for this long did nothing. Steam itself may have to start first.
pub const NO_START_MS: f64 = 2.0 * 60_000.0;

/// How long Dota may take to read its files: a slow disk had it at the item table two minutes after
/// its start (report 3YCDZJ).
pub const LOADING_MS: f64 = 180_000.0;
/// How long after Play Dota is expected to come up.
pub const ON_ITS_WAY_MS: f64 = 30_000.0;

/// Dota closing seconds after Play. Only a launch from the app's Play button counts; a session of
/// a minute or more is a normal one, whoever started it. Nothing is switched off on its own.
#[derive(Debug)]
pub struct CrashWatch {
    launched_at: Option<f64>,
    started_at: Option<f64>,
    from_play: bool,
    /// Play was pressed and no Dota has been seen since
    waiting: Option<f64>,
    pub quick_ms: f64,
    pub launch_window_ms: f64,
}

impl Default for CrashWatch {
    fn default() -> Self {
        CrashWatch {
            launched_at: None,
            started_at: None,
            from_play: false,
            waiting: None,
            quick_ms: QUICK_MS,
            launch_window_ms: LAUNCH_WINDOW_MS,
        }
    }
}

/// Whether Dota crashed between `since` and `now` (ms): it writes a dump as it goes down, beside its
/// program (dota2_2026_1211_134624_0_accessviolation.mdmp) or in Steam's own folder
/// (dumps/crash_dota2.exe_20261211134624_1.dmp), and none when the player closes it. The files are only
/// listed; nothing of the game's process is opened.
pub fn left_a_dump(game: &std::path::Path, steam: Option<&std::path::Path>, since: f64, now: f64) -> bool {
    let any = |dir: std::path::PathBuf, start: &str, end: &str| {
        std::fs::read_dir(dir).into_iter().flatten().flatten().any(|e| {
            let name = e.file_name().to_string_lossy().to_lowercase();
            let at = || e.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok();
            name.starts_with(start)
                && name.ends_with(end)
                && at().is_some_and(|t| (since..=now + 10_000.0).contains(&(t.as_millis() as f64)))
        })
    };
    any(game.join("bin").join("win64"), "dota2", ".mdmp")
        || steam.is_some_and(|s| any(s.join("dumps"), "crash_dota2", ".dmp"))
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

/// The hunt for the mod that closes Dota right after Play (owner/owner_bisect.rs). With no new
/// mods to point at, the answer left is to halve the mods that are on: every run says which half
/// the culprit is in, and the pool shrinks until one mod is left. The machine is pure - it only
/// says what to switch; the switching itself and what the window shows live in the owner and the
/// renderer. Kept in settings between runs of the app, so a hunt survives a restart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bisect {
    /// every mod that was on when the hunt started; "restore" gives exactly these back
    original: Vec<String>,
    /// the mods the culprit can still be
    pool: Vec<String>,
    /// the half of the pool left on for the run being tried
    on: Vec<String>,
    step: usize,
    /// the culprit, once a run left one mod: it is off and every other mod is back on
    found: Option<String>,
}

/// What one step switches: these ids off, these on (library records).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BisectStep {
    pub on: Vec<String>,
    pub off: Vec<String>,
}

impl Bisect {
    /// A hunt over these enabled mods (library order), or none when there are not two to split.
    pub fn start(enabled: Vec<String>) -> Option<(Bisect, BisectStep)> {
        if enabled.len() < 2 {
            return None;
        }
        let pool = enabled.clone();
        // the tried half is rounded up, so the pool shrinks on every answer, including a crash
        // that keeps the tried half
        let on = pool[..pool.len().div_ceil(2)].to_vec();
        let b = Bisect { original: enabled, pool, on, step: 1, found: None };
        // everything was on already, so the first step only switches the other half off
        let off = b.original.iter().filter(|id| !b.on.contains(id)).cloned().collect();
        Some((b, BisectStep { on: vec![], off }))
    }

    /// The run this state set up came back: `crashed` is whether Dota closed early again. The
    /// answer is the next state (kept until restore) and what to switch for it.
    pub fn outcome(&self, crashed: bool) -> (Option<Bisect>, BisectStep) {
        if self.found.is_some() {
            // the hunt is over and the mods stand as its last step left them: nothing to switch
            return (Some(self.clone()), BisectStep::default());
        }
        let pool: Vec<String> = if crashed {
            self.on.clone()
        } else {
            self.pool.iter().filter(|id| !self.on.contains(id)).cloned().collect()
        };
        if pool.len() == 1 {
            // one mod left to blame: it goes off and everything else comes back on
            let found = pool[0].clone();
            let next = Bisect { pool, found: Some(found.clone()), ..self.clone() };
            let on = self.original.iter().filter(|id| **id != found).cloned().collect();
            return (Some(next), BisectStep { on, off: vec![found] });
        }
        if pool.is_empty() {
            // nothing left to blame - mods were switched behind the hunt's back. Give up and
            // hand back what the hunt started with.
            return (None, self.restore());
        }
        let on = pool[..pool.len().div_ceil(2)].to_vec();
        let off = self.original.iter().filter(|id| !on.contains(id)).cloned().collect();
        let next = Bisect { pool, on: on.clone(), step: self.step + 1, ..self.clone() };
        (Some(next), BisectStep { on, off })
    }

    /// The hunt over: the mods it started with back on, nothing off.
    pub fn restore(&self) -> BisectStep {
        BisectStep { on: self.original.clone(), off: vec![] }
    }

    pub fn step(&self) -> usize {
        self.step
    }
    pub fn on(&self) -> &[String] {
        &self.on
    }
    pub fn pool(&self) -> &[String] {
        &self.pool
    }
    pub fn original(&self) -> &[String] {
        &self.original
    }
    pub fn found(&self) -> Option<&str> {
        self.found.as_deref()
    }

    /// The shape kept in settings ("bisect").
    pub fn to_json(&self) -> Value {
        json!({
            "original": self.original,
            "pool": self.pool,
            "on": self.on,
            "step": self.step,
            "found": self.found,
        })
    }

    /// That shape back. Anything else - a hand-edited settings file, an older app - reads as no
    /// hunt at all: a state that could never end would switch the user's mods around forever.
    pub fn from_json(v: &Value) -> Option<Bisect> {
        let ids =
            |k: &str| -> Option<Vec<String>> { Some(v.get(k)?.as_array()?.iter().map(crate::js::string).collect()) };
        let original = ids("original")?;
        let pool = ids("pool")?;
        let on = ids("on")?;
        let step = v.get("step").map(crate::js::to_number).filter(|n| *n >= 1.0)? as usize;
        let found = match v.get("found") {
            None | Some(Value::Null) => None,
            Some(f) => Some(crate::js::string(f)),
        };
        if found.is_none() && pool.len() < 2 {
            return None;
        }
        if found.is_some() && pool.len() != 1 {
            return None;
        }
        Some(Bisect { original, pool, on, step, found })
    }
}

impl CrashWatch {
    /// Play was pressed.
    pub fn launched(&mut self, now: f64) {
        self.launched_at = Some(now);
        self.waiting = Some(now);
    }

    /// Whether the game may be reading its item table now: open for less than `LOADING_MS`, or on
    /// its way after Play.
    pub fn loading(&self, open: bool, now: f64) -> bool {
        match (open, self.started_at) {
            (true, Some(at)) => now - at < LOADING_MS,
            // open before the watch first looked: since when is not known
            (true, None) => true,
            (false, _) => self.waiting.is_some_and(|at| now - at < ON_ITS_WAY_MS),
        }
    }

    /// When the Dota that is open now was first seen.
    pub fn started(&self) -> Option<f64> {
        self.started_at
    }

    /// Whether Play has gone unanswered for `NO_START_MS`: true once for each Play. A computer that
    /// slept in between proves nothing, so a wait past the launch window is dropped.
    pub fn never_came(&mut self, open: bool, now: f64) -> bool {
        let Some(at) = self.waiting else { return false };
        let waited = now - at;
        if open || waited >= NO_START_MS {
            self.waiting = None;
        }
        !open && (NO_START_MS..self.launch_window_ms).contains(&waited)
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

    /// This test program is a process with no window of its own.
    #[cfg(windows)]
    #[test]
    fn a_process_without_a_window_is_told_apart() {
        let _turn = crate::fatal_error::WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
        assert!(!any_window_of(&[std::process::id()]));
        assert!(!any_window_of(&[]));
    }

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

#[cfg(test)]
mod bisect_tests {
    use super::*;

    fn ids(n: usize) -> Vec<String> {
        (1..=n).map(|i| format!("m{i}")).collect()
    }

    #[test]
    fn one_mod_or_none_has_nothing_to_split() {
        assert!(Bisect::start(vec![]).is_none());
        assert!(Bisect::start(ids(1)).is_none());
    }

    #[test]
    fn the_first_step_keeps_the_bigger_half_on_and_switches_the_rest_off() {
        let all = ids(5);
        let (b, step) = Bisect::start(all.clone()).unwrap();
        assert_eq!(b.on(), &all[..3]);
        assert_eq!(step.off, all[3..], "the second half goes off for the first run");
        assert!(step.on.is_empty(), "everything was on already: the first step only switches off");
        assert_eq!(b.step(), 1);
        assert_eq!(b.found(), None);
    }

    #[test]
    fn two_mods_are_over_after_one_run_either_way() {
        // the tried half of two is one mod, so any answer leaves exactly one to blame
        let (b, _) = Bisect::start(ids(2)).unwrap();
        let (next, step) = b.outcome(true);
        let next = next.unwrap();
        assert_eq!(next.found(), Some("m1"), "it crashed with m1 on: m1 is the culprit");
        assert_eq!(step.off, vec!["m1".to_string()]);
        assert_eq!(step.on, vec!["m2".to_string()], "the other mod goes back on");

        let (b, _) = Bisect::start(ids(2)).unwrap();
        let (next, step) = b.outcome(false);
        assert_eq!(next.unwrap().found(), Some("m2"), "it ran clean without m2... m2 is the culprit");
        assert_eq!((step.off, step.on), (vec!["m2".to_string()], vec!["m1".to_string()]));
    }

    #[test]
    fn every_answer_shrinks_the_pool_until_one_is_left() {
        let all = ids(7);
        let (mut b, _) = Bisect::start(all.clone()).unwrap();

        // crash: the culprit is in the tried half
        let (n, step) = b.outcome(true);
        b = n.unwrap();
        assert_eq!(b.pool(), &all[..4]);
        assert_eq!(b.on(), &all[..2]);
        assert_eq!(b.step(), 2);
        assert_eq!(step.off, all[2..], "everything outside the new tried half goes off");

        // clean: the culprit is in the rest of the pool
        let (n, _) = b.outcome(false);
        b = n.unwrap();
        assert_eq!(b.pool(), &all[2..4]);
        assert_eq!(b.on(), &all[2..3]);

        let (n, step) = b.outcome(true);
        b = n.unwrap();
        assert_eq!(b.found(), Some("m3"), "one mod left in the pool is the culprit");
        assert_eq!(step.off, vec!["m3".to_string()]);
        let back: Vec<String> = all.iter().filter(|id| id.as_str() != "m3").cloned().collect();
        assert_eq!(step.on, back, "every other mod goes back on");

        // the hunt stays over: further answers switch nothing
        let (n, step) = b.outcome(true);
        assert_eq!(n.unwrap(), b);
        assert_eq!(step, BisectStep::default());
    }

    #[test]
    fn restore_gives_back_what_the_hunt_started_with() {
        let all = ids(4);
        let (b, _) = Bisect::start(all.clone()).unwrap();
        let step = b.restore();
        assert_eq!((step.on, step.off), (all, vec![]));
    }

    #[test]
    fn a_pool_that_came_back_empty_ends_the_hunt_and_restores() {
        // no honest transition empties the pool; a state that no longer fits the library can
        // (mods switched outside the hunt). The defensive answer is: hunt over, mods restored.
        let b = Bisect::from_json(&json!({
            "original": ["m1", "m2", "m3"], "pool": ["m1", "m2"], "on": ["m1", "m2"], "step": 2, "found": null
        }))
        .unwrap();
        let (next, step) = b.outcome(false);
        assert!(next.is_none());
        assert_eq!(step.off, Vec::<String>::new());
        assert_eq!(step.on, ids(3), "the hunt hands back what it started with");
    }

    #[test]
    fn the_state_survives_a_restart_of_the_app() {
        let (b, _) = Bisect::start(ids(5)).unwrap();
        let b = b.outcome(true).0.unwrap();
        assert_eq!(Bisect::from_json(&b.to_json()), Some(b));
        let (b, _) = Bisect::start(ids(2)).unwrap();
        let b = b.outcome(false).0.unwrap();
        assert_eq!(Bisect::from_json(&b.to_json()), Some(b), "the found state round-trips too");
    }

    #[test]
    fn a_hunt_that_could_never_end_is_not_a_hunt() {
        // a hand-edited settings file: one mod in the pool and no culprit would switch forever
        let bad = json!({"original": ["m1"], "pool": ["m1"], "on": ["m1"], "step": 1, "found": null});
        assert!(Bisect::from_json(&bad).is_none());
        assert!(Bisect::from_json(&json!("nope")).is_none());
        assert!(Bisect::from_json(&json!({})).is_none());
        assert!(Bisect::from_json(
            &json!({"original": ["m1","m2"], "pool": ["m1","m2"], "on": ["m1"], "step": 0, "found": null})
        )
        .is_none());
    }
}

#[cfg(test)]
mod dump_tests {
    #[test]
    fn a_crash_is_found_beside_the_game_and_in_steams_folder() {
        let dir = std::env::temp_dir().join(format!("mm-dumps-{}", uuid::Uuid::new_v4().simple()));
        let (game, steam) = (dir.join("game"), dir.join("steam"));
        std::fs::create_dir_all(game.join("bin").join("win64")).unwrap();
        std::fs::create_dir_all(steam.join("dumps")).unwrap();
        let write = |name: &str| {
            let f = std::fs::File::create(steam.join("dumps").join(name)).unwrap();
            f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_millis(500_000)).unwrap();
        };
        let fell = |since: f64, now: f64| super::left_a_dump(&game, Some(&steam), since, now);
        write("assert_dota2.exe_20261226110123_1.dmp");
        assert!(!fell(400_000.0, 501_000.0), "an assert closes nothing");
        write("crash_dota2.exe_20261226110123_1.dmp");
        assert!(fell(400_000.0, 501_000.0));
        assert!(!fell(501_000.0, 600_000.0), "an older crash");
        assert!(!super::left_a_dump(&game, None, 400_000.0, 501_000.0));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
