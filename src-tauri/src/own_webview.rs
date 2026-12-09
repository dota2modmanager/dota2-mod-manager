//! Our own WebView engine (github.com/dota2modmanager/webview-runtime) for machines whose system
//! engine is missing or broken: WebView2 cut out of a "debloated" Windows, WebKitGTK that draws a
//! black window or crashes in the GPU driver on Linux (#761, #797).
//!
//! The app keeps the system's engine while it works. When the window cannot open, a box offers
//! ours; it is always fetched from the newest release of webview-runtime, the file for this
//! system (Windows: `webview2-setup.exe`, which installs the WebView2 Fixed Version in the app's
//! style; Linux: `runtime.json`, which names the WebKitGTK bundle with its size and SHA-256). Each
//! download is checked against the size and SHA-256 GitHub gives for the release's file. If ours
//! does not help either, the box sends the person to Microsoft's page as before.
//!
//! The engine goes to `<local data>/dota2-mod-manager/webview-runtime`, where webview2-setup.exe
//! and the crate's own tools put it, and `current.json` there names it. A start uses it when it is
//! there and the system's engine is missing or the last start never got its page up (`Health`:
//! counted at start, cleared by the page's first message, `mm_loaded`).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use webview_runtime::{store, system, Health};

const REPO: &str = "dota2modmanager/webview-runtime";
/// Set on the process the app starts again on its own engine, so that one does not start again.
const ON_OWN: &str = "D2MM_ON_OWN_WEBVIEW";
/// Set on the process started after the installer: the pid of the one that failed, which still
/// holds the single-instance lock until it is gone.
const AFTER: &str = "D2MM_AFTER_WEBVIEW_SETUP";
/// Set on a start the app makes again by itself after WebView2 refused for a moment: which try
/// this is, from 1.
const RETRIED: &str = "D2MM_WEBVIEW_RETRIED";
/// Set on a quiet try after another one: the WebView2 codes the incident has seen, comma
/// separated, so its one crash record (crates/mm-core/src/app/crash_log.rs) can list them all.
const CODES: &str = "D2MM_WEBVIEW_CODES";
/// How long each quiet try waits for WebView2 before it starts: about a minute in all. The 4.8.x
/// reports show refusals that long at a start (report 3RC9V7: six failures over 44 s at logon),
/// so half a minute of tries ran out inside the incident.
const TRY_WAITS_MS: [u64; 5] = [1500, 4000, 8000, 15000, 30000];
/// How long a fetch of our engine waits for the internet to come up before it fails: at logon
/// the machine is often still offline (os error 11001 in the reports).
const NETWORK_BUDGET_MS: u64 = 60_000;
const NETWORK_POLL_MS: u64 = 2_000;

/// The box was shown in this process already: a failure after it says only what it always did.
static OFFERED: AtomicBool = AtomicBool::new(false);
/// This process runs on our own engine.
static ON_OWN_ENGINE: AtomicBool = AtomicBool::new(false);

/// Where the engine goes. A checkout's build may be pointed elsewhere (`D2MM_WEBVIEW_BASE`), for
/// testing; a release never is, since another folder would be another program's browser in the
/// window, the reason main.rs drops every WEBVIEW2_* variable.
pub fn base() -> PathBuf {
    if cfg!(debug_assertions) {
        if let Some(dir) = std::env::var_os("D2MM_WEBVIEW_BASE") {
            return dir.into();
        }
    }
    dirs::data_local_dir().unwrap_or_default().join("dota2-mod-manager").join("webview-runtime")
}

fn health() -> Health {
    Health::open(&base().join("health"))
}

/// `D2MM_OWN_WEBVIEW=1` asks for ours, `=0` forbids it (webview_runtime::FORCE_VAR).
fn forced() -> Option<bool> {
    match std::env::var(webview_runtime::FORCE_VAR).as_deref() {
        Ok("1") => Some(true),
        Ok("0") => Some(false),
        _ => None,
    }
}

/// A checkout's build is killed and restarted all day: it switches only when asked.
fn active() -> bool {
    match forced() {
        Some(f) => f,
        None => !cfg!(debug_assertions),
    }
}

/// Whether this process uses our engine: the box then has nothing more of ours to offer.
pub fn on_own() -> bool {
    ON_OWN_ENGINE.load(Ordering::Relaxed)
}

/// What a start does with the facts (kept apart from the machine for the tests).
#[derive(Debug, PartialEq, Eq)]
enum Start {
    System,
    Own,
    Offer,
}

/// The system's engine while it works. Ours when it is there and the system has no engine or the
/// last start failed. Without ours, the box after two failed starts in a row (one may be the
/// person closing the app while it loads), or at once when the system has no engine at all.
fn start(system_ok: bool, failed_starts: u32, installed: bool, forced: Option<bool>) -> Start {
    match forced {
        Some(false) => return Start::System,
        Some(true) => return if installed { Start::Own } else { Start::Offer },
        None => {}
    }
    match (installed, system_ok) {
        (true, false) => Start::Own,
        (true, true) if failed_starts >= 1 => Start::Own,
        (false, false) => Start::Offer,
        (false, true) if failed_starts >= 2 => Start::Offer,
        _ => Start::System,
    }
}

/// First thing in main, before the window: picks the engine. On Windows after the `WEBVIEW2_*`
/// variables are dropped (main.rs), since it sets one of them itself; on Linux before
/// `host_libs_once`, and when it returns true the process runs on ours and must not mix the
/// host's libraries in.
pub fn at_start() -> bool {
    wait_for_the_failed_one();
    if std::env::var_os(ON_OWN).is_some() {
        std::env::remove_var(ON_OWN);
        ON_OWN_ENGINE.store(true, Ordering::Relaxed);
        return true;
    }
    if !active() {
        return false;
    }
    let health = health();
    match decision(&health) {
        Start::Own => use_own(health.software_rendering()),
        _ => false,
    }
}

fn decision(health: &Health) -> Start {
    start(system::engine_present(), health.failed_starts(), store::current(&base()).is_some(), forced())
}

/// After the command line's runs (which open no window and must not ask): the box, when ours is
/// needed and not here yet. Installed, the start goes on with it. A start Windows made at logon
/// (`--background`) asks nothing: it waits for the network, fetches ours quietly, and gives up
/// without a word when that does not work. `portable` and `identifier` name the data folder for
/// that one crash record (the same way main.rs finds it).
pub fn offer_at_start(argv: &[String], portable: Option<&Path>, identifier: &str) {
    // a quiet try after a passing refusal asks nothing: the last one that fails shows the box
    if on_own() || !active() || quiet_try() > 0 || decision(&health()) != Start::Offer {
        return;
    }
    if mm_core::tray::started_hidden(argv) {
        quiet_offer(argv, portable, identifier);
        return;
    }
    OFFERED.store(true, Ordering::Relaxed);
    if offer(false) == Outcome::Installed {
        use_own(false);
    }
}

/// The logon start: no box on a desktop nobody is at. Wait for the internet (offline at logon in
/// the reports), fetch our engine quietly when it comes up, and when that does not work either,
/// leave the incident's one crash record and go without a word. Returns only when the start goes
/// on with our engine; otherwise the process is replaced (Linux) or exited (Windows).
fn quiet_offer(argv: &[String], portable: Option<&Path>, identifier: &str) {
    let why = match quiet_install() {
        // Windows: the environment is set and the start goes on; Linux: exec replaces this
        // process and returns only when that failed
        Outcome::Installed if use_own(false) => {
            return;
        }
        Outcome::Installed => "our WebView engine installed, but the app could not start again on it",
        _ => {
            "our WebView engine could not be fetched: the internet did not come up in a minute, or the download failed"
        }
    };
    let dir = crate::command_line::user_data_dir(argv, portable, identifier);
    mm_core::crash_log::record_now(
        &dir,
        env!("CARGO_PKG_VERSION"),
        "main",
        &format!("a quiet start at logon gave up: {why}"),
    );
    std::process::exit(1);
}

/// The fetch of our engine with no asking and no progress box: what a start at logon runs.
#[cfg(windows)]
fn quiet_install() -> Outcome {
    match run_setup() {
        Ok(outcome) => outcome,
        Err(e) => {
            mm_core::say!("our WebView could not be installed: {e}");
            Outcome::Failed
        }
    }
}

#[cfg(target_os = "linux")]
fn quiet_install() -> Outcome {
    match install_linux(None) {
        Ok(()) => Outcome::Installed,
        Err(e) => {
            mm_core::say!("our WebView could not be installed: {e}");
            Outcome::Failed
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
fn quiet_install() -> Outcome {
    Outcome::Failed
}

/// Counted before the window is built, after the command line's runs (which open none).
pub fn begin() {
    if active() || on_own() {
        let _ = health().begin();
    }
}

/// The page's first message: this start worked.
pub fn ready() {
    let _ = health().ready();
}

/// The engine named in current.json, for this process.
fn use_own(software: bool) -> bool {
    let Some(current) = store::current(&base()) else { return false };
    let dir = PathBuf::from(&current.folder);
    #[cfg(windows)]
    {
        std::env::set_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", &dir);
        if software {
            std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", "--disable-gpu");
        }
        ON_OWN_ENGINE.store(true, Ordering::Relaxed);
        true
    }
    #[cfg(target_os = "linux")]
    {
        // the app links libwebkit2gtk itself: it starts again with the bundle's environment
        let own_glibc = glibc_floor(&dir).is_some_and(|floor| system::needs_own_glibc(&system::host(), &floor));
        let launch = store::linux_launch(&dir, software, own_glibc);
        restart_on(&launch);
        false
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (dir, software);
        false
    }
}

/// The oldest host glibc the bundle runs on with the host's loader (linux/build.sh writes it).
#[cfg(target_os = "linux")]
fn glibc_floor(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("share/doc/GLIBC.txt")).ok()?;
    let floor = text.trim();
    (!floor.is_empty()).then(|| floor.to_string())
}

/// Replaces this process with the app on the bundle's environment. Returns only if that failed:
/// the app then goes on with the system's engine.
#[cfg(target_os = "linux")]
fn restart_on(launch: &webview_runtime::Launch) {
    use std::os::unix::process::CommandExt;
    let exe = std::path::Path::new("/proc/self/exe").read_link().unwrap_or_else(|_| "/proc/self/exe".into());
    // the AppImage's runtime points LD_LIBRARY_PATH and the like at the image; the bundle's own
    // variables replace them
    let mut cmd = launch.command(exe.as_os_str(), std::env::args_os().skip(1));
    cmd.env(ON_OWN, "1");
    let err = cmd.exec();
    mm_core::say!("could not start again on our own WebView engine: {err}");
}

/// The process started after the installer waits for the one that failed: its single-instance
/// lock would otherwise send this start to a process that is going away.
fn wait_for_the_failed_one() {
    let Some(pid) = std::env::var(AFTER).ok().and_then(|p| p.parse::<u32>().ok()) else { return };
    std::env::remove_var(AFTER);
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !h.is_null() {
            WaitForSingleObject(h, 15_000);
            CloseHandle(h);
        }
    }
    #[cfg(not(windows))]
    let _ = pid;
    // the failed start's WebView2 processes close a moment after it, and an update of WebView2
    // takes longer: each try waits more
    if let Some(ms) = wait_before(quiet_try()) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

/// Which quiet try this process is (0: a start of the person's own).
fn quiet_try() -> u32 {
    std::env::var(RETRIED).ok().and_then(|n| n.parse().ok()).unwrap_or(0)
}

fn wait_before(try_no: u32) -> Option<u64> {
    try_no.checked_sub(1).and_then(|i| TRY_WAITS_MS.get(i as usize).copied())
}

/// WebView2 refusals that pass. Nearly every refusal at a start is a momentary one: the engine is
/// still held by the copy before this one (closed from the tray, or restarted by an update), is
/// updating itself, or the whole Windows session is still coming up at logon. The 4.8.x reports
/// show runs of refusals up to a minute long, mostly at Windows sign-in, on machines where
/// WebView2 works the rest of the time, and under half a dozen different codes - a list of the
/// codes seen so far always misses the next one (0x80010108 after #1036). So every creation
/// refusal is tried again, except the ones that cannot pass on a second try that changes nothing:
/// - `0x80070057` (E_INVALIDARG): the arguments the app itself gives the engine are wrong; every
///   try gives the same ones.
/// - `0x800700c1` (ERROR_BAD_EXE_FORMAT): the engine's files are broken or of the wrong
///   architecture; every try reads the same files.
///
/// An engine that is not there at all is caught before the window (`offer_at_start`), so a
/// "could not find the webview runtime" that gets this far is one in the middle of an update.
fn passing(reason: &str) -> bool {
    let r = reason.to_lowercase();
    if !r.contains("webview") {
        return false;
    }
    const PERMANENT: [&str; 2] = ["0x80070057", "0x800700c1"];
    !PERMANENT.iter().any(|c| r.contains(c))
}

/// The first HRESULT-shaped code in the reason, lowercase ("0x80070005").
fn code_of(reason: &str) -> Option<String> {
    let r = reason.to_lowercase();
    let mut at = 0;
    while let Some(i) = r[at..].find("0x") {
        let from = at + i + 2;
        let hex: String = r[from..].chars().take(8).collect();
        if hex.len() == 8 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Some(format!("0x{hex}"));
        }
        at = from;
    }
    None
}

/// The incident's codes as "0x80070005 x4, 0x80010108": each code once, in the order first seen,
/// with how many tries answered it.
fn summarize_codes(codes: &[&str]) -> String {
    let mut seen: Vec<(&str, usize)> = Vec::new();
    for code in codes {
        match seen.iter_mut().find(|(s, _)| s == code) {
            Some((_, n)) => *n += 1,
            None => seen.push((code, 1)),
        }
    }
    seen.iter()
        .map(|(code, n)| if *n > 1 { format!("{code} x{n}") } else { (*code).to_string() })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The last start of a quiet chain adds the codes all of them saw to its one crash record
/// (crates/mm-core/src/app/crash_log.rs): the record of an incident says what WebView2 answered
/// across the whole minute, not just the last refusal.
pub fn annotate_incident(reason: &str) {
    let chain: Vec<String> =
        std::env::var(CODES).unwrap_or_default().split(',').filter(|s| !s.is_empty()).map(str::to_string).collect();
    // a first, lonely failure carries its own code in the panic text already
    if chain.is_empty() || !reason.to_lowercase().contains("webview") {
        return;
    }
    let mut codes = chain;
    if let Some(code) = code_of(reason) {
        codes.push(code);
    }
    let list: Vec<&str> = codes.iter().map(String::as_str).collect();
    let word = if codes.len() == 1 { "refusal" } else { "refusals" };
    mm_core::crash_log::annotate(&format!(
        "webview startup: {} {word} in a row: {}",
        codes.len(),
        summarize_codes(&list)
    ));
}

/// A start WebView2 refused for a moment: start again, quietly, after this process is gone, each
/// try waiting longer (`TRY_WAITS_MS`). True when the new start is on its way; when the tries are
/// used up, or the box was shown in this process already, the box shows as before.
pub fn retry_after_failure(reason: &str) -> bool {
    let next = quiet_try() + 1;
    if !passing(reason) || OFFERED.load(Ordering::Relaxed) || wait_before(next).is_none() {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    // the incident's codes travel with the try, so its last one can list them all
    let mut codes = std::env::var(CODES).unwrap_or_default();
    if let Some(code) = code_of(reason) {
        if !codes.is_empty() {
            codes.push(',');
        }
        codes.push_str(&code);
    }
    let mut cmd = std::process::Command::new(exe);
    cmd.args(std::env::args_os().skip(1)).env(AFTER, std::process::id().to_string()).env(RETRIED, next.to_string());
    if !codes.is_empty() {
        cmd.env(CODES, &codes);
    }
    cmd.spawn().is_ok()
}

/// What the wait for the internet does next (pure, for the tests): go on when it is up, sleep one
/// poll, or give up when the budget is through.
#[derive(Debug, PartialEq, Eq)]
enum Wait {
    Go,
    Sleep(u64),
    GiveUp,
}

fn network_wait(online: bool, elapsed_ms: u64, budget_ms: u64, poll_ms: u64) -> Wait {
    if online {
        return Wait::Go;
    }
    if elapsed_ms >= budget_ms {
        return Wait::GiveUp;
    }
    Wait::Sleep(poll_ms.min(budget_ms - elapsed_ms))
}

/// Whether the internet answers: at logon the DNS itself is what is not up yet (os error 11001 in
/// the reports), and a name that resolves means the download can be tried.
fn online() -> bool {
    use std::net::ToSocketAddrs;
    ("api.github.com", 443).to_socket_addrs().is_ok_and(|mut addrs| addrs.next().is_some())
}

/// Waits for the internet within the budget. True when it came up, false when the budget ran out.
fn wait_for_network() -> bool {
    let start = std::time::Instant::now();
    loop {
        let elapsed = start.elapsed().as_millis() as u64;
        match network_wait(online(), elapsed, NETWORK_BUDGET_MS, NETWORK_POLL_MS) {
            Wait::Go => return true,
            Wait::GiveUp => return false,
            Wait::Sleep(ms) => std::thread::sleep(std::time::Duration::from_millis(ms)),
        }
    }
}

/// The start failed for want of a WebView (startup_failure.rs, on the main thread). Returns true
/// when it was handled here: ours offered and the app started again on it, or the person said no.
/// False: show the message as before (with Microsoft's link), since ours is already in use or was
/// offered in this process.
pub fn after_failure() -> bool {
    if on_own() || OFFERED.swap(true, Ordering::Relaxed) || forced() == Some(false) {
        return false;
    }
    match offer(true) {
        Outcome::Installed => {
            // Linux replaces this process with one on the bundle; Windows starts a new one, which
            // waits for this one to go
            if cfg!(target_os = "linux") {
                use_own(false);
            } else {
                start_again();
            }
            true
        }
        Outcome::Declined | Outcome::Cancelled => true,
        Outcome::Failed => false,
    }
}

/// A new process of the app, which picks our engine at its start.
fn start_again() {
    let Ok(exe) = std::env::current_exe() else { return };
    let _ = std::process::Command::new(exe)
        .args(std::env::args_os().skip(1))
        .env(AFTER, std::process::id().to_string())
        .spawn();
}

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Installed,
    /// No to ours (on Windows Microsoft's page was opened instead).
    Declined,
    Cancelled,
    Failed,
}

// ---- the newest release ----------------------------------------------------------------------

#[derive(serde::Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(serde::Deserialize, Clone)]
struct Asset {
    name: String,
    size: u64,
    /// `sha256:<hex>`, as GitHub gives it for every release file
    #[serde(default)]
    digest: Option<String>,
    browser_download_url: String,
}

impl Asset {
    fn sha256(&self) -> Option<&str> {
        self.digest.as_deref()?.strip_prefix("sha256:")
    }
}

/// The file each system needs from the release.
fn asset_name() -> Option<&'static str> {
    if cfg!(windows) {
        Some("webview2-setup.exe")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("runtime.json")
    } else {
        None
    }
}

/// Rustls with its own roots: a stripped Windows' certificate store is often cut too.
fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::Rustls).build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .user_agent(concat!("dota2-mod-manager/", env!("CARGO_PKG_VERSION")))
        .build()
        .new_agent()
}

/// This system's file in the newest release of webview-runtime.
fn latest_asset(agent: &ureq::Agent) -> Result<(String, Asset), String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let text = agent
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("{url}: {e}"))?
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("{url}: {e}"))?;
    pick(serde_json::from_str(&text).map_err(|e| format!("{url}: {e}"))?)
}

fn pick(release: Release) -> Result<(String, Asset), String> {
    let name = asset_name().ok_or("no engine of ours for this system")?;
    let asset = release
        .assets
        .iter()
        .find(|a| a.name == name)
        .cloned()
        .ok_or_else(|| format!("release {} has no {name}", release.tag_name))?;
    if asset.sha256().is_none() {
        return Err(format!("release {} gives no SHA-256 for {name}", release.tag_name));
    }
    Ok((release.tag_name, asset))
}

/// Downloads `asset` to `dest`, checked against its size and SHA-256.
fn download(agent: &ureq::Agent, asset: &Asset, dest: &Path) -> Result<(), String> {
    let sha = asset.sha256().ok_or("no SHA-256")?;
    let body = agent
        .get(&asset.browser_download_url)
        .call()
        .map_err(|e| format!("{}: {e}", asset.browser_download_url))?
        .into_body()
        .into_with_config()
        .limit(asset.size + 1)
        .reader();
    let mut file = std::fs::File::create(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let done = webview_runtime::fetch::copy_checked(body, &mut file, asset.size, sha, &mut |_, _| {});
    drop(file);
    if let Err(e) = done {
        let _ = std::fs::remove_file(dest);
        return Err(format!("{}: {e}", asset.name));
    }
    Ok(())
}

// ---- Windows: MessageBox and webview2-setup.exe ----------------------------------------------

#[cfg(windows)]
use crate::startup_failure::WEBVIEW2;

#[cfg(windows)]
fn offer(after_failure: bool) -> Outcome {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IDNO, IDYES, MB_ICONWARNING, MB_YESNOCANCEL};
    let lead = if system::engine_present() {
        // the engine is there and refused to start (logon, an update in progress): "missing or
        // broken" would send the person reinstalling what they have
        "Dota 2 Mod Manager не запустился: Microsoft Edge WebView2 установлен, но не запустился, \
         хотя приложение пробовало снова около минуты.\n\
         Dota 2 Mod Manager could not start: Microsoft Edge WebView2 is installed but did not \
         start, though the app kept trying for about a minute."
    } else if after_failure {
        "Dota 2 Mod Manager не запустился: Microsoft Edge WebView2 не найден или сломан.\n\
         Dota 2 Mod Manager could not start: Microsoft Edge WebView2 is missing or broken."
    } else {
        "Окно Dota 2 Mod Manager не открывается: Microsoft Edge WebView2 не найден или сломан.\n\
         Dota 2 Mod Manager's window does not open: Microsoft Edge WebView2 is missing or broken."
    };
    let text = format!(
        "{lead}\n\n\
         Скачать наш WebView? Он ставится в папку приложения, без прав администратора и без Edge \
         (около 440 МБ).\n\
         Download our own WebView? It goes into the app's folder, needs no administrator rights \
         and no Edge (about 440 MB).\n\n\
         Да / Yes — скачать наш / download ours\n\
         Нет / No — страница Microsoft / Microsoft's page\n\
         Отмена / Cancel — закрыть / close"
    );
    match message(&text, MB_YESNOCANCEL | MB_ICONWARNING) {
        IDYES => match run_setup() {
            Ok(Outcome::Failed) | Err(_) => {
                microsoft_after_ours_failed();
                Outcome::Cancelled
            }
            Ok(o) => o,
        },
        IDNO => {
            open(WEBVIEW2);
            Outcome::Declined
        }
        _ => Outcome::Cancelled,
    }
}

/// Fetches webview2-setup.exe from the newest release and runs it.
#[cfg(windows)]
fn run_setup() -> Result<Outcome, String> {
    // a start at logon is offline while the machine comes up: wait for the internet before failing
    if !wait_for_network() {
        return Err("the internet did not come up in a minute".into());
    }
    let agent = agent();
    let (tag, asset) = latest_asset(&agent)?;
    let dir = std::env::temp_dir().join(format!("d2mm-webview-{tag}"));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let exe = dir.join(&asset.name);
    download(&agent, &asset, &exe)?;
    let result = dir.join("result.json");
    let status = std::process::Command::new(&exe)
        .arg("--base")
        .arg(base())
        .arg("--result")
        .arg(&result)
        .status()
        .map_err(|e| format!("{}: {e}", exe.display()))?;
    let _ = std::fs::remove_dir_all(&dir);
    // 0 the engine is there, 2 the person cancelled, 1 (or anything else) it failed and said why
    Ok(match status.code() {
        Some(0) if store::current(&base()).is_some() => Outcome::Installed,
        Some(2) => Outcome::Cancelled,
        _ => Outcome::Failed,
    })
}

/// Ours did not help: Microsoft's page, as before - unless the system's engine is installed, in
/// which case there is nothing to install and the honest advice is to try again later (this is
/// mostly a start at logon with the internet not up yet).
#[cfg(windows)]
fn microsoft_after_ours_failed() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IDYES, MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_YESNO};
    if system::engine_present() {
        let text = "Системный WebView2 установлен, но не запустился, а наш WebView скачать не удалось \
                    (возможно, нет интернета). Попробуй запустить приложение позже.\n\
                    The system's WebView2 is installed but did not start, and our own WebView could not \
                    be downloaded (the internet may be down). Try starting the app again later.";
        message(text, MB_OK | MB_ICONWARNING);
        return;
    }
    let text = "Наш WebView поставить не удалось. Установи Microsoft Edge WebView2 отсюда:\n\
                Our WebView could not be installed. Install Microsoft Edge WebView2 from here:\n"
        .to_string()
        + WEBVIEW2
        + "\n\nОткрыть страницу загрузки? / Open the download page now?";
    if message(&text, MB_YESNO | MB_ICONERROR) == IDYES {
        open(WEBVIEW2);
    }
}

#[cfg(windows)]
fn message(body: &str, style: u32) -> i32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_SETFOREGROUND, MB_TOPMOST};
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (text, title) = (wide(body), wide("Dota 2 Mod Manager"));
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), style | MB_SETFOREGROUND | MB_TOPMOST) }
}

/// The default browser, through the shell (no Tauri app exists to ask).
#[cfg(windows)]
pub fn open(url: &str) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (verb, url) = (wide("open"), wide(url));
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            url.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

// ---- Linux: zenity or kdialog, and the WebKitGTK bundle ---------------------------------------

#[cfg(target_os = "linux")]
mod ask {
    use std::process::{Command, Stdio};

    /// zenity (GNOME, most desktops) or kdialog (KDE), whichever the host has: a separate
    /// process with the host's own libraries, so it opens where the app's WebKit could not.
    pub fn tool() -> Option<&'static str> {
        let path = std::env::var_os("PATH")?;
        ["zenity", "kdialog"].into_iter().find(|t| std::env::split_paths(&path).any(|d| d.join(t).is_file()))
    }

    pub fn command(tool: &str) -> Command {
        let mut cmd = Command::new(tool);
        // from the AppImage the image's libraries would be loaded into the host's program
        mm_core::host_env::apply(&mut cmd);
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        cmd
    }

    pub fn yes_no(tool: &str, text: &str, yes: &str, no: &str) -> bool {
        let mut cmd = command(tool);
        if tool == "zenity" {
            cmd.args(["--question", "--title", "Dota 2 Mod Manager", "--width", "520", "--text", text]);
            cmd.args(["--ok-label", yes, "--cancel-label", no]);
        } else {
            cmd.args(["--title", "Dota 2 Mod Manager", "--yes-label", yes, "--no-label", no, "--yesno", text]);
        }
        cmd.status().is_ok_and(|s| s.success())
    }

    pub fn error(tool: &str, text: &str) {
        let mut cmd = command(tool);
        if tool == "zenity" {
            cmd.args(["--error", "--title", "Dota 2 Mod Manager", "--width", "520", "--text", text]);
        } else {
            cmd.args(["--title", "Dota 2 Mod Manager", "--error", text]);
        }
        let _ = cmd.status();
    }
}

#[cfg(target_os = "linux")]
fn offer(after_failure: bool) -> Outcome {
    let lead = if after_failure {
        "Dota 2 Mod Manager не запустился: WebKitGTK в системе не работает.\n\
         Dota 2 Mod Manager could not start: the system's WebKitGTK does not work."
    } else {
        "Окно Dota 2 Mod Manager в прошлый раз не открылось: похоже, WebKitGTK в системе не работает.\n\
         Dota 2 Mod Manager's window did not open last time: the system's WebKitGTK seems not to work."
    };
    let text = format!(
        "{lead}\n\n\
         Скачать наш WebView? Это WebKitGTK со всеми библиотеками, для любого дистрибутива; он \
         ставится в папку приложения, без root (около 170 МБ).\n\
         Download our own WebView? It is WebKitGTK with all its libraries, for any distribution; \
         it goes into the app's folder, without root (about 170 MB)."
    );
    let Some(tool) = ask::tool() else {
        mm_core::say!("{text}\n\n(no zenity or kdialog to ask with; run with D2MM_OWN_WEBVIEW=1 to fetch it)");
        if forced() != Some(true) {
            return Outcome::Cancelled;
        }
        return match install_linux(None) {
            Ok(()) => Outcome::Installed,
            Err(e) => {
                mm_core::say!("our WebView could not be installed: {e}");
                Outcome::Failed
            }
        };
    };
    if !ask::yes_no(tool, &text, "Скачать / Download", "Нет / No") {
        return Outcome::Declined;
    }
    match install_linux(Some(tool)) {
        Ok(()) => Outcome::Installed,
        Err(e) if e == "cancelled" => Outcome::Cancelled,
        Err(e) => {
            ask::error(
                tool,
                &format!(
                    "Наш WebView поставить не удалось / Our WebView could not be installed:\n{e}\n\n\
                     Пришли это в наш Discord. / Send this to our Discord.\n{}",
                    crate::startup_failure::report_path().display()
                ),
            );
            Outcome::Failed
        }
    }
}

/// The newest release's runtime.json, then the bundle it names, with zenity's progress bar.
#[cfg(target_os = "linux")]
fn install_linux(tool: Option<&str>) -> Result<(), String> {
    use std::io::Write;
    // a start at logon is offline while the machine comes up: wait for the internet before failing
    if !wait_for_network() {
        return Err("the internet did not come up in a minute".into());
    }
    let agent = agent();
    let (tag, asset) = latest_asset(&agent)?;
    let manifest_file = std::env::temp_dir().join(format!("d2mm-webview-{tag}-runtime.json"));
    download(&agent, &asset, &manifest_file)?;
    let text = std::fs::read_to_string(&manifest_file).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&manifest_file);
    let manifest = webview_runtime::Manifest::parse(&text).map_err(|e| e.to_string())?;
    let runtime = manifest.for_this_platform().ok_or_else(|| format!("release {tag} has no engine for this system"))?;

    let mut bar = (tool == Some("zenity"))
        .then(|| {
            let mut cmd = ask::command("zenity");
            cmd.args([
                "--progress",
                "--title",
                "Dota 2 Mod Manager",
                "--width",
                "520",
                "--auto-close",
                "--percentage",
                "0",
            ]);
            cmd.arg("--text").arg(format!("Скачиваю наш WebView / Downloading our WebView ({tag})"));
            cmd.stdin(std::process::Stdio::piped());
            cmd.spawn().ok()
        })
        .flatten();
    webview_runtime::fetch::CANCEL.store(false, Ordering::Relaxed);
    let mut last = u64::MAX;
    let result = store::install(&base(), runtime, &mut |done, size| {
        let pct = (done * 99).checked_div(size).unwrap_or(0);
        if pct == last {
            return;
        }
        last = pct;
        if let Some(child) = bar.as_mut() {
            // zenity's Cancel ends it: the next write fails, and the download stops
            let ok = child.stdin.as_mut().is_some_and(|s| writeln!(s, "{pct}").is_ok());
            if !ok || child.try_wait().ok().flatten().is_some() {
                webview_runtime::fetch::CANCEL.store(true, Ordering::Relaxed);
            }
        }
    });
    if let Some(mut child) = bar {
        if let Some(mut s) = child.stdin.take() {
            let _ = writeln!(s, "100");
        }
        let _ = child.wait();
    }
    match result {
        Ok(_) => Ok(()),
        Err(webview_runtime::Error::Cancelled) => Err("cancelled".into()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
fn offer(_after_failure: bool) -> Outcome {
    Outcome::Failed
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_creation_refusal_is_tried_again_except_the_permanent_ones() {
        use super::passing;
        // the codes the 4.8.x reports show in runs that end on their own, at logon mostly
        for reason in [
            "failed to create webview: WebView2 error: HRESULT 0x80070005 (Access denied)",
            "failed to create webview: WebView2 error: HRESULT 0x80080005",
            "failed to create webview: WebView2 error: WindowsError(Error { code: HRESULT(0x800700AA) })",
            "failed to create webview: WebView2 error: WindowsError(Error { code: HRESULT(0x80070002) })",
            "failed to create webview: WebView2 error: WindowsError(Error { code: HRESULT(0x800705B4) })",
            // RPC_E_DISCONNECTED, reports JGPY9W P66WW3 WV4GTR: a list of codes always misses the next one
            "failed to create webview: WebView2 error: WindowsError(Error { code: HRESULT(0x80010108) })",
            "failed to create webview: WebView2 error: HRESULT 0x80004005",
            "runtime error: Could not find the webview runtime, make sure it is installed",
        ] {
            assert!(passing(reason), "must be tried again: {reason}");
        }
        // not a WebView creation failure at all
        assert!(!passing("Access denied (os error 5) 0x80070005"));
        assert!(!passing("index out of bounds"));
        // permanent: the same try with the same arguments and the same files fails the same way
        assert!(!passing("failed to create webview: WebView2 error: HRESULT 0x80070057 (Invalid argument)"));
        assert!(!passing("failed to create webview: WebView2 error: HRESULT 0x800700C1"));
    }

    #[test]
    fn quiet_tries_wait_longer_and_fill_about_a_minute() {
        use super::wait_before;
        assert_eq!(wait_before(0), None, "a start of the person's own waits for nothing");
        let waits: Vec<u64> = (1..).map_while(wait_before).collect();
        assert!(waits.windows(2).all(|w| w[0] < w[1]), "each try waits longer");
        assert!(waits.iter().all(|w| *w <= 30_000), "no single wait runs away");
        // report 3RC9V7: six refusals over 44 s at logon - the budget has to outlast that
        let total = waits.iter().sum::<u64>();
        assert!((55_000..=60_000).contains(&total), "about a minute in all, got {total} ms");
        assert_eq!(wait_before(waits.len() as u32 + 1), None, "after the last try the box shows");
    }

    #[test]
    fn the_wait_for_the_internet_stays_in_its_budget() {
        use super::{network_wait, Wait};
        assert_eq!(network_wait(true, 0, 60_000, 2_000), Wait::Go);
        assert_eq!(network_wait(false, 0, 60_000, 2_000), Wait::Sleep(2_000));
        assert_eq!(network_wait(false, 59_000, 60_000, 2_000), Wait::Sleep(1_000), "the last sleep ends at the budget");
        assert_eq!(network_wait(false, 60_000, 60_000, 2_000), Wait::GiveUp);
        assert_eq!(network_wait(false, 90_000, 60_000, 2_000), Wait::GiveUp);
    }

    #[test]
    fn the_incident_collects_its_codes_across_the_chain() {
        use super::{code_of, summarize_codes};
        assert_eq!(
            code_of("failed to create webview: WebView2 error: WindowsError(Error { code: HRESULT(0x80010108) })")
                .as_deref(),
            Some("0x80010108")
        );
        assert_eq!(code_of("runtime error: Could not find the webview runtime").as_deref(), None);
        assert_eq!(code_of("a short 0x1234 number").as_deref(), None, "an HRESULT is eight hex digits");
        assert_eq!(
            summarize_codes(&["0x80070005", "0x80070005", "0x80010108", "0x80070005"]),
            "0x80070005 x3, 0x80010108"
        );
        assert_eq!(summarize_codes(&[]), "");
    }

    use super::*;

    #[test]
    fn the_system_engine_while_it_works() {
        assert_eq!(start(true, 0, false, None), Start::System);
        assert_eq!(start(true, 0, true, None), Start::System, "ours is there, but the system's works");
        assert_eq!(start(true, 1, false, None), Start::System, "one failed start may be a closed app");
    }

    #[test]
    fn ours_when_the_system_has_none_or_failed() {
        assert_eq!(start(false, 0, true, None), Start::Own);
        assert_eq!(start(true, 1, true, None), Start::Own);
        assert_eq!(start(false, 0, false, None), Start::Offer);
        assert_eq!(start(true, 2, false, None), Start::Offer);
    }

    #[test]
    fn the_switch_wins() {
        assert_eq!(start(true, 0, true, Some(true)), Start::Own);
        assert_eq!(start(true, 0, false, Some(true)), Start::Offer);
        assert_eq!(start(false, 5, true, Some(false)), Start::System);
    }

    fn asset(name: &str, digest: Option<&str>) -> Asset {
        Asset {
            name: name.into(),
            size: 1,
            digest: digest.map(String::from),
            browser_download_url: format!("https://x/{name}"),
        }
    }

    #[test]
    fn the_newest_release_gives_this_systems_file_with_its_hash() {
        let release = || Release {
            tag_name: "v9.9.9".into(),
            assets: vec![
                asset("webview2-setup.exe", Some("sha256:aa")),
                asset("runtime.json", Some("sha256:bb")),
                asset("webview-runtime-linux-x64", Some("sha256:cc")),
            ],
        };
        match asset_name() {
            Some(name) => {
                let (tag, a) = pick(release()).unwrap();
                assert_eq!((tag.as_str(), a.name.as_str()), ("v9.9.9", name));
                assert!(a.sha256().is_some());
            }
            None => assert!(pick(release()).is_err()),
        }
        let unhashed = Release {
            tag_name: "v1".into(),
            assets: vec![asset("webview2-setup.exe", None), asset("runtime.json", None)],
        };
        assert!(pick(unhashed).is_err(), "a file without a hash is not run");
        assert!(pick(Release { tag_name: "v1".into(), assets: vec![] }).is_err());
    }
}

/// The newest release over the network, and its file for this system checked by its hash:
/// `cargo test -p dota2-mod-manager --bin dota2-mod-manager -- --ignored newest_release`.
#[cfg(test)]
mod live {
    use super::*;

    #[test]
    #[ignore = "network"]
    fn newest_release_file_downloads_and_matches_its_hash() {
        let agent = agent();
        let (tag, asset) = latest_asset(&agent).unwrap();
        let dir = std::env::var_os("D2MM_LIVE_OUT").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let dest = dir.join(&asset.name);
        download(&agent, &asset, &dest).unwrap();
        assert_eq!(std::fs::metadata(&dest).unwrap().len(), asset.size);
        println!("{tag}: {} ({} bytes) -> {}", asset.name, asset.size, dest.display());
        // a file that differs by a byte is refused
        let mut wrong = asset.clone();
        wrong.digest = Some(format!("sha256:{}", "0".repeat(64)));
        assert!(download(&agent, &wrong, &dir.join("wrong.bin")).is_err());
        assert!(!dir.join("wrong.bin").exists(), "and not left behind");
    }
}
