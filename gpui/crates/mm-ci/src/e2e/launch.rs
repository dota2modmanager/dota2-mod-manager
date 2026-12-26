//! One launch of the app for the end-to-end run, held to the sandbox: with steps for its own
//! hands, or, for a release that is still Electron, a script for its window. And a picture of the
//! window, where the machine has something to take one with.

use std::ffi::OsString;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde_json::{json, Value};

use super::sandbox::{current_platform, home_in, Places};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A file's contents, or None when it is not there. A log with a byte that is not UTF-8 is still
/// read: taken for missing, it would hide the panic written in it.
pub fn read_if_there(file: &Path) -> Option<String> {
    fs::read(file).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

pub fn json_if_there(file: &Path) -> Option<Value> {
    serde_json::from_str(&read_if_there(file)?).ok()
}

pub fn beside(file: &Path, suffix: &str) -> PathBuf {
    let mut name: OsString = file.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// Whether the program is a release of the Electron app: its code lies beside it.
pub fn is_electron(app: &Path, exists: impl Fn(&Path) -> bool) -> bool {
    let Some(dir) = app.parent() else {
        return false;
    };
    if exists(&dir.join("resources").join("app.asar")) {
        return true;
    }
    dir.parent()
        .is_some_and(|p| exists(&p.join("Resources").join("app.asar")))
}

/// Stop a launched child and its entire process tree/group.
pub fn stop_child(child: &mut Child) {
    if matches!(child.try_wait(), Ok(Some(_))) {
        return;
    }
    let pid = child.id();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let ok = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .is_ok_and(|s| s.success());
        if !ok {
            let _ = child.kill();
        }
    }
    #[cfg(unix)]
    {
        // Put in its own process group at spawn (`process_group(0)`), so killing `-pid` stops
        // the child and every descendant without needing any extra crate.
        let ok = Command::new("kill")
            .args(["-9", &format!("-{pid}")])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !ok {
            let _ = child.kill();
        }
    }
    let _ = child.wait();
}

/// Ensures a spawned program and its children are always stopped, even if mm-ci returns early or panics.
pub struct ChildGuard {
    child: Option<Child>,
}

impl ChildGuard {
    pub fn new(child: Child) -> Self {
        Self { child: Some(child) }
    }

    pub fn id(&self) -> u32 {
        self.child.as_ref().map_or(0, Child::id)
    }

    pub fn try_wait(&mut self) -> std::io::Result<Option<ExitStatus>> {
        match self.child.as_mut() {
            Some(c) => {
                let res = c.try_wait()?;
                if res.is_some() {
                    self.child = None;
                }
                Ok(res)
            }
            None => Ok(None),
        }
    }

    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            stop_child(&mut child);
        }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        self.stop();
    }
}

// PrintWindow with PW_RENDERFULLCONTENT: the window alone, drawn by Direct3D, though others cover it
pub const PRINT_WINDOW: &str = "
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -Namespace E2E -Name Win -MemberDefinition @'
[DllImport(\"user32.dll\")] public static extern bool SetProcessDPIAware();
[DllImport(\"user32.dll\")] public static extern bool GetWindowRect(IntPtr h, int[] r);
[DllImport(\"user32.dll\")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
'@
[void][E2E.Win]::SetProcessDPIAware()
$h = (Get-Process -Id $env:E2E_PID).MainWindowHandle
$r = New-Object 'int[]' 4
if ($h -eq 0 -or -not [E2E.Win]::GetWindowRect($h, $r)) { exit 1 }
$b = New-Object Drawing.Bitmap ($r[2] - $r[0]), ($r[3] - $r[1])
$g = [Drawing.Graphics]::FromImage($b)
$dc = $g.GetHdc()
[void][E2E.Win]::PrintWindow($h, $dc, 2)
$g.ReleaseHdc($dc)
$b.Save($env:E2E_PICTURE)
";

fn run_with_timeout(
    program: &str,
    args: &[&str],
    extra_env: &[(&str, &str)],
    timeout: Duration,
) -> bool {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for &(k, v) in extra_env {
        cmd.env(k, v);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let Ok(child) = cmd.spawn() else {
        return false;
    };
    let mut guard = ChildGuard::new(child);
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        match guard.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Err(_) => return false,
        }
    }
    guard.stop();
    false
}

/// Encode a PowerShell script as UTF-16LE base64 for `-EncodedCommand`.
pub fn encode_powershell(script: &str) -> String {
    let utf16: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64::engine::general_purpose::STANDARD.encode(&utf16)
}

/// A picture of the app's window, or None: having nothing to take it with fails nothing.
pub fn take_picture(pid: u32, file: &Path) -> Option<PathBuf> {
    let title = "Dota 2 Mod Manager";
    let timeout = Duration::from_secs(15);
    let file_s = file.to_string_lossy().into_owned();
    let platform = current_platform();
    if platform == "win32" {
        let encoded = encode_powershell(PRINT_WINDOW);
        let pid_s = pid.to_string();
        return run_with_timeout(
            "powershell",
            &["-NoProfile", "-NonInteractive", "-EncodedCommand", &encoded],
            &[("E2E_PID", &pid_s), ("E2E_PICTURE", &file_s)],
            timeout,
        )
        .then(|| file.to_path_buf());
    }
    // the whole screen, so only where nobody's own windows are on it
    if platform == "darwin" {
        let in_ci = std::env::var("CI").is_ok_and(|v| !v.is_empty());
        return (in_ci && run_with_timeout("screencapture", &["-x", &file_s], &[], timeout))
            .then(|| file.to_path_buf());
    }
    if run_with_timeout("import", &["-window", title, &file_s], &[], timeout) {
        return Some(file.to_path_buf());
    }
    let xwd = if file_s.ends_with(".png") {
        PathBuf::from(format!("{}.xwd", &file_s[..file_s.len() - 4]))
    } else {
        file.to_path_buf()
    };
    let xwd_s = xwd.to_string_lossy().into_owned();
    run_with_timeout("xwd", &["-name", title, "-out", &xwd_s], &[], timeout).then_some(xwd)
}

/// What the app is started with, so that nothing of it lands outside the sandbox.
pub fn surroundings(
    places: &Places,
    steps: Option<&Path>,
    extra: &[(String, String)],
) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = home_in(&places.sandbox, current_platform())
        .env
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string_lossy().into_owned()))
        .collect();
    env.push((
        "MM_GPUI_USER_DATA".into(),
        places.user_data.to_string_lossy().into_owned(),
    ));
    if let Some(file) = steps {
        env.push(("MM_GPUI_HANDS".into(), file.to_string_lossy().into_owned()));
    }
    for (k, v) in extra {
        env.push((k.clone(), v.clone()));
    }
    env
}

#[derive(Debug, Clone)]
pub struct LaunchOptions {
    pub steps: Option<Value>,
    pub stays: bool,
    pub size: Option<[u32; 2]>,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub timeout_ms: u64,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            steps: None,
            stays: false,
            size: None,
            args: Vec::new(),
            env: Vec::new(),
            timeout_ms: 180_000,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LaunchOutcome {
    pub result: Option<Value>,
    pub exit_code: Option<i32>,
    pub error: Option<String>,
    pub timed_out: bool,
    pub seconds: f64,
}

fn describe_exit(status: ExitStatus) -> (Option<i32>, Option<String>) {
    if let Some(code) = status.code() {
        return (Some(code), None);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(sig) = status.signal() {
            return (None, Some(format!("ended by signal {sig}")));
        }
    }
    (None, None)
}

/// One launch: `steps` for the window's hands, `stays` when the last of them ends the app by
/// itself, `size` for the window whatever the screen, no steps for a start that is to end on its
/// own. Comes back once the app is gone, with what its hands said, or with why they said nothing.
pub fn launch(
    app: &Path,
    places: &Places,
    out: &Path,
    label: &str,
    opts: &LaunchOptions,
) -> Result<LaunchOutcome, String> {
    let file = places.sandbox.join("hands").join(format!("{label}.json"));
    let log_path = out.join(format!("{label}.log"));
    let log_out = File::create(&log_path).map_err(|e| format!("{}: {e}", log_path.display()))?;
    let log_err = log_out
        .try_clone()
        .map_err(|e| format!("{}: {e}", log_path.display()))?;

    if let Some(steps) = &opts.steps {
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        let mut payload = serde_json::Map::new();
        payload.insert("ms".into(), json!(opts.timeout_ms));
        payload.insert("stays".into(), json!(opts.stays));
        if let Some([w, h]) = opts.size {
            payload.insert("size".into(), json!([w, h]));
        }
        payload.insert("steps".into(), steps.clone());
        fs::write(&file, Value::Object(payload).to_string())
            .map_err(|e| format!("{}: {e}", file.display()))?;
    }

    let began = Instant::now();
    let mut cmd = Command::new(app);
    cmd.arg(format!("--write-jail={}", places.sandbox.display()))
        .args(&opts.args)
        .current_dir(&places.sandbox)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log_out))
        .stderr(Stdio::from(log_err));
    for (k, v) in surroundings(
        places,
        opts.steps.as_ref().map(|_| file.as_path()),
        &opts.env,
    ) {
        cmd.env(k, v);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }

    let child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return Ok(LaunchOutcome {
                result: json_if_there(&beside(&file, ".answer.json")),
                exit_code: None,
                error: Some(format!("could not start {}: {e}", app.display())),
                timed_out: false,
                seconds: began.elapsed().as_secs_f64(),
            });
        }
    };
    let mut guard = ChildGuard::new(child);

    // the app stops its hands by itself at timeout_ms, and a window that hangs a little after
    let deadline = Instant::now() + Duration::from_millis(opts.timeout_ms + 30_000);
    let mut gone: Option<(Option<i32>, Option<String>)> = None;
    let mut pictures: u64 = 0;
    let answer_path = beside(&file, ".answer.json");

    while gone.is_none() && Instant::now() < deadline {
        match guard.try_wait() {
            Ok(Some(status)) => {
                gone = Some(describe_exit(status));
                break;
            }
            Ok(None) => {}
            Err(e) => {
                gone = Some((None, Some(e.to_string())));
                break;
            }
        }
        if let Some(asked) =
            json_if_there(&answer_path).and_then(|v| v.get("picture").and_then(Value::as_u64))
        {
            if asked > pictures {
                pictures = asked;
                let pic_name = if asked > 1 {
                    format!("{label}-{asked}.png")
                } else {
                    format!("{label}.png")
                };
                take_picture(guard.id(), &out.join(pic_name));
                let _ = fs::write(beside(&file, &format!(".picture-{asked}")), b"");
            }
        }
        thread::sleep(Duration::from_millis(100));
    }

    let timed_out = gone.is_none();
    if timed_out {
        guard.stop();
        thread::sleep(Duration::from_millis(1000)); // let Windows release the files before the disk is read
    }
    let (exit_code, error) = gone.unwrap_or((None, None));
    Ok(LaunchOutcome {
        result: json_if_there(&answer_path),
        exit_code,
        error,
        timed_out,
        seconds: began.elapsed().as_secs_f64(),
    })
}

/// One launch of an Electron release, which answers its script beside the picture it takes of itself.
pub fn launch_electron(
    app: &Path,
    places: &Places,
    out: &Path,
    label: &str,
    script: &str,
    timeout_ms: u64,
) -> Result<LaunchOutcome, String> {
    let shot = out.join(format!("{label}.png"));
    let log_path = out.join(format!("{label}.log"));
    let log_out = File::create(&log_path).map_err(|e| format!("{}: {e}", log_path.display()))?;
    let log_err = log_out
        .try_clone()
        .map_err(|e| format!("{}: {e}", log_path.display()))?;

    let mut args = vec![
        format!("--user-data-dir={}", places.user_data.display()),
        format!("--write-jail={}", places.sandbox.display()),
    ];
    if cfg!(target_os = "linux") {
        args.push("--no-sandbox".into());
    }

    let began = Instant::now();
    let mut cmd = Command::new(app);
    cmd.args(&args)
        .env("MM_SHOT", &shot)
        .env("MM_EVAL", script)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log_out))
        .stderr(Stdio::from(log_err));
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }

    let child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return Ok(LaunchOutcome {
                result: json_if_there(&beside(&shot, ".eval.json")),
                exit_code: None,
                error: Some(format!("could not start {}: {e}", app.display())),
                timed_out: false,
                seconds: began.elapsed().as_secs_f64(),
            });
        }
    };
    let mut guard = ChildGuard::new(child);

    let err_path = beside(&shot, ".err.txt");
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let mut gone: Option<(Option<i32>, Option<String>)> = None;
    let there = || shot.exists() || err_path.exists();

    while gone.is_none() && !there() && Instant::now() < deadline {
        if let Ok(Some(status)) = guard.try_wait() {
            gone = Some(describe_exit(status));
            break;
        }
        thread::sleep(Duration::from_millis(200));
    }
    let timed_out = gone.is_none() && !there();
    thread::sleep(Duration::from_millis(1500));
    guard.stop();
    thread::sleep(Duration::from_millis(2500));

    let (exit_code, spawn_err) = gone.unwrap_or((None, None));
    Ok(LaunchOutcome {
        result: json_if_there(&beside(&shot, ".eval.json")),
        exit_code,
        error: spawn_err.or_else(|| read_if_there(&err_path)),
        timed_out,
        seconds: began.elapsed().as_secs_f64(),
    })
}
