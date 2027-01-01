//! The app's own crashes, kept for the next start: a Rust panic on any thread is written to
//! `crashes.json` in the app's data the moment it happens, since a panic on the main thread ends the
//! process before anything else could say so.
//!
//! The next start reads it twice. The usage statistics count the new ones (`crash:app`, only a
//! number, app/telemetry.rs), and the window offers to send a report about them
//! (renderer/ui/crash.ts): the report itself goes only on the user's word, or on its own when they
//! ticked "send these without asking" once.
//!
//! The text is the panic's message and where in our code it was raised, with the home folder taken
//! out, the same as everything else in the support report. On Windows each crash also keeps the
//! stack as `module+offset` frames (`frames`): a release is built without symbols, and the PDB its
//! build leaves in CI turns them into our files and lines (tools/dev/symbolize-crash.mjs).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};

pub const FILE: &str = "crashes.json";
/// Older ones fall off: ten crashes in a row say the same thing as twenty.
const KEPT: usize = 10;
const TEXT_MAX: usize = 4000;

struct Target {
    dir: PathBuf,
    version: String,
}

static TARGET: OnceLock<Target> = OnceLock::new();
#[cfg(windows)]
static NATIVE_INSTALLED: OnceLock<()> = OnceLock::new();
#[cfg(windows)]
static IN_NATIVE: AtomicBool = AtomicBool::new(false);
/// The filter that was there before ours (WebView2 or the windowing library may set one): it
/// still gets its turn after the record is written.
#[cfg(windows)]
static PREV_FILTER: OnceLock<windows_sys::Win32::System::Diagnostics::Debug::LPTOP_LEVEL_EXCEPTION_FILTER> =
    OnceLock::new();
static SKIP: AtomicBool = AtomicBool::new(false);

/// What the window knows and a crash needs. Both run inside a program that is falling: no locks that
/// could be held, no panics, nothing slow.
pub struct Around {
    /// Lines on the state at the crash (the graphics driver, how long the app was up, where its
    /// window was), put under the crash's text.
    pub describe: fn() -> String,
    /// A graphics driver fell and the crash is written down: the window may start the app again.
    pub driver_fell: fn(),
}

static AROUND: OnceLock<Around> = OnceLock::new();

pub fn around(a: Around) {
    let _ = AROUND.set(a);
}

/// Whether a module draws for the program: the makers' Direct3D drivers and Windows' own side of them.
pub fn is_graphics_driver(module: &str) -> bool {
    let name = module.to_ascii_lowercase();
    [
        "nvwgf2um",
        "nvd3dum",
        "nvldumd",
        "nvgpucomp",
        "atidxx",
        "amdxx",
        "amdxc",
        "igd",
        "igc",
        "d3d11.dll",
        "dxgi.dll",
        "d3d10warp",
    ]
    .iter()
    .any(|d| name.starts_with(d))
}

/// Whether the thread that fell never ran our code. `frames` is the fault, the handler's own frames,
/// and then the fault again with what called it; without the second part there is nothing to go by.
pub fn foreign_thread(frames: &str, ours: &str) -> bool {
    // a module's name can hold spaces, so the first frame ends at the space after its offset
    let Some(offset) = frames.find("+0x") else { return false };
    let first = frames[offset..].find(' ').map_or(frames.len(), |end| offset + end);
    match frames[first..].rfind(&frames[..first]) {
        Some(at) => !frames[first + at..].contains(&format!("{ours}+0x")),
        None => false,
    }
}
static NOTE: Mutex<Option<String>> = Mutex::new(None);

/// The next recorded crash is dropped: the shell starts the app again quietly after a WebView
/// refusal, and the incident's one record is written by the last try in the chain, not by every
/// one of them (a logon incident used to leave six identical records behind).
pub fn skip_next() {
    SKIP.store(true, Ordering::Relaxed);
}

/// A line added to the next recorded crash's text: the shell says what a chain of quiet starts
/// saw (the WebView2 codes of the whole incident) before the last of them writes its record.
pub fn annotate(line: &str) {
    if let Ok(mut note) = NOTE.lock() {
        *note = Some(line.to_string());
    }
}

fn take_skip() -> bool {
    SKIP.swap(false, Ordering::Relaxed)
}

fn take_note() -> Option<String> {
    // Non-blocking: the unhandled exception filter also passes through `record_with`, and a
    // crashing thread could already hold this lock.
    NOTE.try_lock().ok().and_then(|mut note| note.take())
}

/// Chains a panic hook (and on Windows, a native unhandled exception filter) that writes each
/// crash to `dir/crashes.json`. Once per process; the hook before it (the shell's failed-start
/// box) still runs first.
pub fn install(dir: PathBuf, version: String) {
    if TARGET.set(Target { dir, version }).is_err() {
        return;
    }
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        before(info);
        let Some(target) = TARGET.get() else { return };
        let thread = std::thread::current().name().unwrap_or("worker").to_string();
        let at = crate::mods_listing::iso_now();
        record_with(&target.dir, &target.version, &thread, &message(info), &frames(), &at);
    }));
    #[cfg(windows)]
    install_native();
}

/// Human-readable name for the common Windows native exception codes.
pub fn exception_name(code: u32) -> Option<&'static str> {
    match code {
        0xC000_0005 => Some("access violation"),
        0xC000_00FD => Some("stack overflow"),
        0xC000_0409 => Some("stack buffer overrun / fail-fast"),
        0x8000_0003 => Some("breakpoint"),
        0xC000_001D => Some("illegal instruction"),
        0xE06D_7363 => Some("C++ exception"),
        _ => None,
    }
}

/// Keeps only the file name of a module path so crash records never carry folders.
fn module_file_name(path: &str) -> &str {
    let name = path.rsplit(['\\', '/']).next().unwrap_or("");
    if name.is_empty() {
        "?"
    } else {
        name
    }
}

/// Formats the crash text for a Windows native exception.
pub fn native_text(code: u32, module: &str, offset: usize) -> String {
    let file = module_file_name(module);
    match exception_name(code) {
        Some(name) => format!("native exception 0x{code:08X} ({name}) at {file}+{offset:#x}"),
        None => format!("native exception 0x{code:08X} at {file}+{offset:#x}"),
    }
}

/// What an access violation was after, as a second line of the crash's text (the first one groups the
/// reports): an address near nought is an empty pointer, any other a pointer to memory given back or
/// written over. Empty for other exceptions.
pub fn access_line(code: u32, params: &[usize]) -> String {
    let (0xC000_0005, [kind, address, ..]) = (code, params) else { return String::new() };
    let kind = match kind {
        0 => "reading",
        1 => "writing",
        8 => "running",
        _ => "touching",
    };
    format!("\n  {kind} {address:#x}")
}

/// Registers a Windows unhandled exception filter so native crashes (access violations, stack
/// overflows, faults in WebView2 or injected DLLs) leave a record in `crashes.json` before
/// handing control back to Windows Error Reporting. Once per process.
#[cfg(windows)]
pub fn install_native() {
    use windows_sys::Win32::System::Diagnostics::Debug::SetUnhandledExceptionFilter;
    if NATIVE_INSTALLED.set(()).is_err() {
        return;
    }
    // SAFETY: `unhandled_exception_filter` matches the Windows callback ABI and lives for the process.
    let prev = unsafe { SetUnhandledExceptionFilter(Some(unhandled_exception_filter)) };
    let _ = PREV_FILTER.set(prev);
    #[cfg(debug_assertions)]
    if std::env::var_os("MM_CRASH_NATIVE").as_deref() == Some(std::ffi::OsStr::new("1")) {
        // SAFETY: debug-only manual test trigger gated on MM_CRASH_NATIVE=1. Reads an aligned
        // non-null unmapped address so Rust's debug null-pointer check does not panic before the fault.
        unsafe {
            let _ = std::ptr::read_volatile(0x10usize as *const u8);
        }
    }
}

#[cfg(windows)]
const EXCEPTION_STACK_OVERFLOW: u32 = 0xC000_00FD;

#[cfg(windows)]
unsafe extern "system" fn unhandled_exception_filter(
    info: *const windows_sys::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS,
) -> i32 {
    use windows_sys::Win32::System::Diagnostics::Debug::EXCEPTION_CONTINUE_SEARCH;

    let Some(target) = TARGET.get() else {
        return EXCEPTION_CONTINUE_SEARCH;
    };
    if info.is_null() || IN_NATIVE.swap(true, Ordering::SeqCst) {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    // SAFETY: Windows provides a valid `EXCEPTION_POINTERS`; `ExceptionRecord` is null-checked.
    let rec = unsafe { (*info).ExceptionRecord };
    if rec.is_null() {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    let (code, addr) = unsafe { ((*rec).ExceptionCode as u32, (*rec).ExceptionAddress) };
    let (module, offset) = module_of(addr);
    // SAFETY: the record is not null, and Windows says how many of its parameters are set
    let asked = unsafe {
        let n = ((*rec).NumberParameters as usize).min((*rec).ExceptionInformation.len());
        access_line(code, &(&(*rec).ExceptionInformation)[..n])
    };
    let text = native_text(code, &module, offset) + &asked;
    let fault_frame = format!("{module}+{offset:#x}");
    // On stack overflow the remaining guard stack is tiny: avoid walking frames.
    let stack = if code == EXCEPTION_STACK_OVERFLOW { fault_frame } else { native_frames(&fault_frame) };
    let ours = module_of(unhandled_exception_filter as *const core::ffi::c_void).0;
    let whose = if foreign_thread(&stack, &ours) { "\n  on a thread without the app's code" } else { "" };
    let at = crate::mods_listing::iso_now();
    record_with(&target.dir, &target.version, "native", &(text + whose), &stack, &at);
    if let Some(a) = AROUND.get().filter(|_| is_graphics_driver(&module)) {
        (a.driver_fell)();
    }
    match PREV_FILTER.get().copied().flatten() {
        // SAFETY: the filter Windows handed back, called with the pointers it gave us
        Some(prev) => unsafe { prev(info) },
        None => EXCEPTION_CONTINUE_SEARCH,
    }
}

/// The panic's message and the line it came from.
fn message(info: &std::panic::PanicHookInfo) -> String {
    let msg = info
        .payload()
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| info.payload().downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "panic".into());
    match info.location() {
        Some(l) => format!("{msg}\n  at {}:{}", l.file(), l.line()),
        None => msg,
    }
}

/// How the home folder is written once it is taken out.
const HOME_MARK: &str = if cfg!(windows) { "%USERPROFILE%" } else { "~" };

fn is_sep(c: char) -> bool {
    c == '\\' || c == '/'
}

/// The length of `folder` at the start of `text`, in any case and with any slashes: `C:/Users/me`
/// and the `C:\\Users\\me` of a string printed with its escapes are the same folder.
fn folder_at(text: &str, folder: &str) -> Option<usize> {
    let mut rest = text;
    let mut want = folder.chars().peekable();
    while let Some(w) = want.next() {
        let c = rest.chars().next()?;
        if is_sep(w) {
            while want.next_if(|c| is_sep(*c)).is_some() {}
            if !is_sep(c) {
                return None;
            }
            rest = rest.trim_start_matches(is_sep);
        } else {
            if c != w && !c.to_lowercase().eq(w.to_lowercase()) {
                return None;
            }
            rest = &rest[c.len_utf8()..];
        }
    }
    Some(text.len() - rest.len())
}

/// The length of a short 8.3 name at the start of `text` (`CD06~1`, `MISHA~1.PET`): what Windows
/// gives old programs, and TEMP, in place of a profile name that is long or not Latin.
fn short_name_at(text: &str) -> Option<usize> {
    let tilde = text.find('~').filter(|i| (1..=6).contains(&text[..*i].chars().count()))?;
    if text[..tilde].contains(|c: char| is_sep(c) || c.is_whitespace() || c == '"') {
        return None;
    }
    let digits = text[tilde + 1..].bytes().take_while(u8::is_ascii_digit).count();
    let end = tilde + 1 + digits;
    let ext = text[end..].strip_prefix('.').map_or(0, |e| e.bytes().take_while(u8::is_ascii_alphanumeric).count());
    (digits > 0).then_some(if (1..=3).contains(&ext) { end + 1 + ext } else { end })
}

/// The home folder written as %USERPROFILE% (or ~) wherever it appears in the text.
pub fn scrub(text: &str, home: Option<&str>) -> String {
    let Some(home) = home.map(String::from).or_else(crate::diagnostics::home_dir) else { return text.into() };
    let home = home.trim_end_matches(is_sep);
    if home.len() < 3 {
        return text.into();
    }
    // `C:\Users\`, where the short name stands; a home right under the root has no such folder
    let users = home.rfind(is_sep).map(|i| &home[..=i]).filter(|p| p.len() > 3);
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let short = || {
            let at = folder_at(rest, users?)?;
            Some(at + short_name_at(&rest[at..])?)
        };
        if let Some(n) = folder_at(rest, home).or_else(short) {
            out.push_str(HOME_MARK);
            rest = &rest[n..];
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

/// Every absolute path in the text written as `<path>`: a drive letter (`D:\\Games\\...`), a UNC
/// share, a Unix home or mount, or the home folder `scrub` has already marked. A path runs to the
/// end of the line, a quote, or a `: ` / `, ` / `; ` after it, so a folder with spaces in its name
/// goes whole.
pub fn scrub_paths(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mark: Vec<char> = HOME_MARK.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let starts_path = |i: usize| -> bool {
        let before_ok = i == 0 || !chars[i - 1].is_alphanumeric();
        let drive = i + 2 < chars.len()
            && chars[i].is_ascii_alphabetic()
            && chars[i + 1] == ':'
            && (chars[i + 2] == '\\' || chars[i + 2] == '/');
        let unc = i + 1 < chars.len() && chars[i] == '\\' && chars[i + 1] == '\\';
        let rest: String = chars[i..chars.len().min(i + 8)].iter().collect();
        let unix = ["/home/", "/Users/", "/mnt/", "/media/", "/run/"].iter().any(|p| rest.starts_with(p));
        let home = chars[i..].starts_with(&mark) && chars.get(i + mark.len()).is_some_and(|c| is_sep(*c));
        before_ok && (drive || unc || unix || home)
    };
    while i < chars.len() {
        if starts_path(i) {
            let mut j = i;
            while j < chars.len() {
                let c = chars[j];
                if c == '\n' || c == '"' || c == '\'' || c == '«' || c == '»' || c == '`' {
                    break;
                }
                if (c == ':' || c == ',' || c == ';') && chars.get(j + 1) == Some(&' ') {
                    break;
                }
                j += 1;
            }
            out.push_str("<path>");
            i = j;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// The user's own mod names written as `<own mod>`, longest first so one inside another goes whole.
pub fn scrub_names(text: &str, names: &[String]) -> String {
    let mut names: Vec<&String> = names.iter().collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    let mut out = text.to_string();
    for n in names {
        out = out.replace(n.as_str(), "<own mod>");
    }
    out
}

/// Where in our code a crash was raised: the `at <file>.rs:<line>` line `message` ends with. The
/// folders a build machine kept a dependency in are cut off, the crate and the line stay.
fn code_place(line: &str) -> Option<String> {
    let place = line.trim().strip_prefix("at ")?;
    let (file, n) = place.rsplit_once(':')?;
    if !file.ends_with(".rs") || n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if scrub_paths(place) == place {
        return (!place.contains(' ')).then(|| place.to_string());
    }
    let place = place.replace('\\', "/");
    let tail = place
        .split_once("/registry/src/")
        .and_then(|(_, t)| t.split_once('/'))
        .or_else(|| place.split_once("/git/checkouts/"))
        .or_else(|| place.rsplit_once('/'))
        .map_or(place.as_str(), |(_, t)| t);
    Some(format!("<path>/{tail}"))
}

pub fn is_code_line(line: &str) -> bool {
    code_place(line).is_some()
}

/// A crash's text for the report that goes on its own: `clean` over everything but the line of our
/// code, which is what the crash is recognised by.
pub fn clean_text(text: &str, clean: &dyn Fn(&str) -> String) -> String {
    let line = |l: &str| code_place(l).map_or_else(|| clean(l), |p| format!("  at {p}"));
    text.lines().map(line).collect::<Vec<_>>().join("\n")
}

/// The stack's `module+0xoffset` frames with a module's folder cut off, should one ever get in.
pub fn clean_frames(frames: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut frame = String::new();
    // a folder's name can hold spaces, so a frame ends at its offset and not at a space
    for part in frames.split(' ') {
        frame.push_str(part);
        if part.rsplit_once("+0x").is_some_and(|(_, n)| n.bytes().all(|b| b.is_ascii_hexdigit())) {
            out.push(module_file_name(&std::mem::take(&mut frame)).to_string());
        } else {
            frame.push(' ');
        }
    }
    if !frame.trim().is_empty() {
        out.push(module_file_name(frame.trim()).to_string());
    }
    out.join(" ")
}

fn path(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

pub fn read(dir: &Path) -> Vec<Value> {
    std::fs::read(path(dir))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
}

fn write(dir: &Path, list: &[Value]) {
    let from = list.len().saturating_sub(KEPT);
    let _ = std::fs::write(path(dir), serde_json::to_vec_pretty(&list[from..]).unwrap_or_default());
}

/// One panic, added to the file. Never panics itself: it runs inside the panic hook.
pub fn record(dir: &Path, version: &str, thread: &str, text: &str, at: &str) {
    record_with(dir, version, thread, text, "", at);
}

/// `record` with the current time, for a failure the shell reports outside a panic (a start at
/// logon that gave up quietly, src-tauri/src/own_webview.rs).
pub fn record_now(dir: &Path, version: &str, thread: &str, text: &str) {
    let at = crate::mods_listing::iso_now();
    record(dir, version, thread, text, &at);
}

/// `record` with the stack's frames, which the window does not show (only the report carries them).
pub fn record_with(dir: &Path, version: &str, thread: &str, text: &str, frames: &str, at: &str) {
    if take_skip() {
        return;
    }
    let mut text: String = scrub(text, None).chars().take(TEXT_MAX).collect();
    if let Some(note) = take_note() {
        text.push('\n');
        text.push_str(&note);
    }
    if let Some(a) = AROUND.get() {
        text.push_str(&(a.describe)());
    }
    let mut entry = json!({ "at": at, "version": version, "thread": thread, "text": text });
    if !frames.is_empty() {
        entry["frames"] = json!(frames);
    }
    let mut list = read(dir);
    list.push(entry);
    write(dir, &list);
}

/// Resolves an address to `(module_file_name, offset_from_base)` with no folder prefix.
#[cfg(windows)]
#[inline(never)]
fn module_of(addr: *const core::ffi::c_void) -> (String, usize) {
    use windows_sys::Win32::System::LibraryLoader::{
        GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
        GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    };
    let mut module = std::ptr::null_mut();
    let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    // SAFETY: with FROM_ADDRESS the "name" is any address; the refcount is left alone
    if unsafe { GetModuleHandleExW(flags, addr as *const u16, &mut module) } == 0 {
        return ("?".to_string(), addr as usize);
    }
    let mut name = [0u16; 260];
    // SAFETY: the buffer is as long as the size passed
    let len = (unsafe { GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32) } as usize).min(name.len());
    let path = String::from_utf16_lossy(&name[..len]);
    let file = module_file_name(&path).to_string();
    (file, (addr as usize).saturating_sub(module as usize))
}

#[cfg(windows)]
#[inline(never)]
fn native_frames(fault_frame: &str) -> String {
    let rest = frames();
    if rest.is_empty() {
        fault_frame.to_string()
    } else {
        format!("{fault_frame} {rest}")
    }
}

/// The stack where the panic was raised, as `module+0xoffset` from the innermost frame out: the
/// return addresses Windows unwinds to, relative to their module's base, so the same build gives
/// the same numbers on every machine. Only file names, never a folder.
#[cfg(windows)]
fn frames() -> String {
    use windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureStackBackTrace;
    // the panic machinery takes the first dozen; 62 is the most the call takes
    const MAX: usize = 62;
    let mut addrs = [std::ptr::null_mut(); MAX];
    // SAFETY: the buffer holds MAX pointers and the call writes at most that many
    let n = unsafe { RtlCaptureStackBackTrace(0, MAX as u32, addrs.as_mut_ptr(), std::ptr::null_mut()) } as usize;
    let mut out = Vec::with_capacity(n);
    for &a in &addrs[..n] {
        let (file, offset) = module_of(a);
        out.push(format!("{file}+{offset:#x}"));
    }
    out.join(" ")
}

#[cfg(not(windows))]
fn frames() -> String {
    String::new()
}

/// The crashes the statistics have not counted yet, marked counted.
pub fn count_new(dir: &Path) -> usize {
    let mut list = read(dir);
    let mut n = 0;
    for c in list.iter_mut() {
        if c.get("counted") != Some(&Value::Bool(true)) {
            c["counted"] = json!(true);
            n += 1;
        }
    }
    if n > 0 {
        write(dir, &list);
    }
    n
}

/// Whether a crash is inside the video card's Vulkan driver, by the module its first line names. On
/// Windows only the 3D view uses Vulkan (the window draws by Direct3D), so the view brought it on.
fn in_vulkan_driver(crash: &Value) -> bool {
    const DRIVERS: [&str; 4] = ["nvoglv64.dll", "amdvlk64.dll", "igvk64.dll", "vulkan-1.dll"];
    let first = crash["text"].as_str().and_then(|t| t.lines().next()).unwrap_or("").to_lowercase();
    DRIVERS.iter().any(|d| first.contains(&format!(" {d}+")))
}

/// The crashes the window has not offered a report about yet: only what the user reads. `again3d` is
/// on one in the video driver that is not the first of the kept ones.
pub fn unseen(dir: &Path) -> Vec<Value> {
    let again = read(dir).iter().filter(|c| in_vulkan_driver(c)).count() > 1;
    unseen_full(dir)
        .into_iter()
        .map(|c| {
            let again3d = again && in_vulkan_driver(&c);
            json!({ "at": c["at"], "version": c["version"], "thread": c["thread"], "text": c["text"], "again3d": again3d })
        })
        .collect()
}

/// The same crashes as written, frames and all: the report carries them, the window does not.
pub fn unseen_full(dir: &Path) -> Vec<Value> {
    read(dir).into_iter().filter(|c| c.get("seen") != Some(&Value::Bool(true))).collect()
}

/// After the window asked (or sent on its own): the next start does not ask about these again.
pub fn mark_seen(dir: &Path) {
    let mut list = read(dir);
    if list.is_empty() {
        return;
    }
    for c in list.iter_mut() {
        c["seen"] = json!(true);
    }
    write(dir, &list);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_crash_in_the_video_driver_is_marked() {
        let dir = std::env::temp_dir().join(format!("mm-crash-again-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let marks = || unseen(&dir).iter().map(|c| c["again3d"] == true).collect::<Vec<_>>();
        record(&dir, "6.12.0", "main", "native exception 0x80000003 (breakpoint) at nvoglv64.dll+0xf63dfd", "a");
        assert_eq!(marks(), [false], "one crash is no habit");
        mark_seen(&dir);
        record(&dir, "6.12.0", "main", "native exception 0xC0000005 (access violation) at nvwgf2umx.dll+0x97014", "b");
        assert_eq!(marks(), [false], "the window's own driver");
        record(&dir, "6.12.0", "main", "native exception 0x80000003 (breakpoint) at nvoglv64.dll+0x18fde8d", "c");
        assert_eq!(marks(), [false, true]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn the_stack_is_kept_as_module_offsets() {
        let f = frames();
        let first = f.split(' ').next().unwrap_or("");
        assert!(first.contains(".exe+0x") || first.contains(".dll+0x"), "{f}");
        assert!(f.split(' ').any(|x| x.contains(".exe+0x")), "this test's own exe is on the stack: {f}");
        assert!(!f.contains('\\') && !f.contains(':'), "file names only: {f}");
    }

    #[test]
    fn an_access_violation_says_what_it_was_after() {
        assert_eq!(access_line(0xC000_0005, &[0, 0x10]), "\n  reading 0x10");
        assert_eq!(access_line(0xC000_0005, &[8, 0x7ff0_0000]), "\n  running 0x7ff00000");
        assert_eq!(access_line(0xC000_0005, &[1]), "");
        assert_eq!(access_line(0x8000_0003, &[0, 0x10]), "");
        let text = native_text(0xC000_0005, "app.exe", 0x20) + &access_line(0xC000_0005, &[1, 0x10]);
        assert!(!text.lines().nth(1).is_some_and(is_code_line), "the reports are grouped by the first line");
    }

    /// A whole stack as people sent it (nvwgf2umx.dll, 79 reports), cut in the middle.
    #[test]
    fn a_stack_says_whether_our_code_was_on_the_thread_that_fell() {
        const APP: &str = "Dota 2 Mod Manager.exe";
        let handler = format!("nvwgf2umx.dll+0xd3e15 {APP}+0x13e4de0 KERNELBASE.dll+0x12c507 ntdll.dll+0xa147e");
        let drivers = format!("{handler} nvwgf2umx.dll+0xd3e15 nvwgf2umx.dll+0xa4ef5a KERNEL32.DLL+0x17374");
        assert!(foreign_thread(&drivers, APP));
        assert!(!foreign_thread(&format!("{drivers} {APP}+0x51f59a ntdll.dll+0x4cc91"), APP));
        // cut off after the handler, or the fault alone: nothing is known
        assert!(!foreign_thread(&handler, APP));
        assert!(!foreign_thread("nvwgf2umx.dll+0xd3e15", APP));
        assert!(!foreign_thread("", APP));
        assert!(foreign_thread(&format!("{APP}+0x10 {APP}+0x20 {APP}+0x10 KERNEL32.DLL+0x1"), "other.exe"));
        assert!(
            is_graphics_driver("nvwgf2umx.dll")
                && is_graphics_driver("igd10um64gen11.dll")
                && is_graphics_driver("D3D11.dll")
        );
        assert!(!is_graphics_driver(APP) && !is_graphics_driver("ntdll.dll") && !is_graphics_driver("RTSSHooks64.dll"));
    }

    #[test]
    fn frames_go_beside_the_text_not_into_it() {
        let _serial = serial();
        let d = tmp("frames");
        record_with(&d, "1.0.0", "main", "boom", "app.exe+0x10 ntdll.dll+0x20", "2026-12-06T00:00:00Z");
        record(&d, "1.0.0", "main", "again", "2026-12-06T00:00:01Z");
        let list = read(&d);
        assert_eq!(list[0]["text"], "boom");
        assert_eq!(list[0]["frames"], "app.exe+0x10 ntdll.dll+0x20");
        assert!(list[1].get("frames").is_none());
        assert_eq!(unseen_full(&d)[0]["frames"], "app.exe+0x10 ntdll.dll+0x20", "the report carries the frames");
        assert!(unseen(&d)[0].get("frames").is_none(), "the window does not");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// `record` reads the process-wide skip flag and note, so tests that record run one at a time:
    /// otherwise one test's `record` takes the note another test just left.
    fn serial() -> std::sync::MutexGuard<'static, ()> {
        static SERIAL: Mutex<()> = Mutex::new(());
        SERIAL.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mm-crash-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_quiet_retry_chain_leaves_one_record_and_it_names_the_incident() {
        let _serial = serial();
        let d = tmp("chain");
        // every try but the last is dropped: the app started again quietly instead of failing
        for _ in 0..5 {
            skip_next();
            record(&d, "4.8.2", "main", "failed to create webview: 0x80070005", "2026-12-09T10:00:00Z");
        }
        assert!(read(&d).is_empty(), "the tries that started the next one leave no record");
        // the last try writes the incident's one record, with what all of them saw
        annotate("webview startup: 6 refusals in a row: 0x80070005 x6");
        record(&d, "4.8.2", "main", "failed to create webview: 0x80070005", "2026-12-09T10:01:00Z");
        let list = read(&d);
        assert_eq!(list.len(), 1, "one crash per incident");
        let text = list[0]["text"].as_str().unwrap();
        assert!(text.contains("failed to create webview"), "{text}");
        assert!(text.contains("0x80070005 x6"), "the record lists the codes of the chain: {text}");
        record(&d, "4.8.2", "main", "an ordinary crash", "2026-12-09T10:02:00Z");
        assert_eq!(read(&d).len(), 2, "the skip and the note are each used once");
        assert_eq!(read(&d)[1]["text"], "an ordinary crash");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_crash_is_kept_counted_once_and_asked_about_once() {
        let _serial = serial();
        let d = tmp("once");
        record(&d, "4.1.0", "main", "index out of bounds\n  at crates/mm-core/src/x.rs:3", "2026-12-02T10:00:00Z");
        assert_eq!(count_new(&d), 1);
        assert_eq!(count_new(&d), 0, "the statistics count a crash once");
        let u = unseen(&d);
        assert_eq!(u.len(), 1);
        assert_eq!(u[0]["version"], "4.1.0");
        assert!(u[0].get("counted").is_none(), "the window gets only what the user reads");
        mark_seen(&d);
        assert!(unseen(&d).is_empty());
        record(&d, "4.1.0", "worker", "again", "2026-12-02T11:00:00Z");
        assert_eq!(unseen(&d).len(), 1, "a new crash is asked about again");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn only_the_newest_ten_stay() {
        let _serial = serial();
        let d = tmp("kept");
        for i in 0..14 {
            record(&d, "4.1.0", "main", &format!("crash {i}"), "2026-12-02T10:00:00Z");
        }
        let all = read(&d);
        assert_eq!(all.len(), KEPT);
        assert_eq!(all[0]["text"], "crash 4");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_home_folder_is_taken_out_of_the_text() {
        let home = if cfg!(windows) { r"C:\Users\Misha" } else { "/home/misha" };
        let text = format!("cannot open {home}\\AppData\\x.vpk; {}", home.to_uppercase());
        let out = scrub(&text, Some(home));
        assert!(!out.to_lowercase().contains(&home.to_lowercase()), "{out}");
        assert_eq!(scrub("no paths here", Some(home)), "no paths here");
    }

    #[test]
    fn the_home_folder_goes_in_every_spelling() {
        let home = r"C:\Users\Миша";
        for text in [
            r"C:\Users\Миша\a",
            "C:/Users/Миша/a",
            r"c:\\users\\МИША\\a",
            r"\\?\C:\Users\Миша\a",
            r"C:\Users\CD06~1\a",
            "C:/USERS/CD06~1.PET/a",
        ] {
            // a letter whose lower case is longer once sent the whole text past the search
            let out = scrub(&format!("İ open {text}: denied"), Some(home));
            assert!(out.contains(HOME_MARK) && out.ends_with("a: denied"), "{text} -> {out}");
            for gone in ["users", "миша", "cd06", ".pet"] {
                assert!(!out.to_lowercase().contains(gone), "{gone} stayed: {text} -> {out}");
            }
        }
        for kept in [r"C:\Users\Public\a", r"D:\Games\PROGRA~1\a", r"C:\Users\Public\b~1"] {
            assert_eq!(scrub(kept, Some(home)), kept);
        }
    }

    #[test]
    fn a_marked_home_is_a_path_like_any_other() {
        let out = scrub_paths(&format!("cannot open {HOME_MARK}/Documents/My Secret/x.vpk: denied"));
        assert_eq!(out, "cannot open <path>: denied");
    }

    #[test]
    fn a_crash_keeps_its_line_of_code_and_no_folder() {
        for (from, to) in [
            ("  at crates/mm-core/src/x.rs:3", "  at crates/mm-core/src/x.rs:3"),
            ("  at /rustc/abc/library/core/src/option.rs:7", "  at /rustc/abc/library/core/src/option.rs:7"),
            (
                r"  at C:\Users\runneradmin\.cargo\registry\src\index.crates.io-1\gpui-0.2.2\src\app.rs:9",
                "  at <path>/gpui-0.2.2/src/app.rs:9",
            ),
            (r"  at D:\Misha Games\src\x.rs:4", "  at <path>/x.rs:4"),
            (r"  at D:\Misha Games\x.js:4", "  at <path>"),
        ] {
            assert_eq!(clean_text(&format!("boom D:\\Secret\\a\n{from}"), &scrub_paths), format!("boom <path>\n{to}"));
        }
        assert_eq!(clean_frames(r"app.exe+0x10 D:\Misha Games\a b.dll+0x2f ?+0x0"), "app.exe+0x10 a b.dll+0x2f ?+0x0");
    }

    #[test]
    fn paths_anywhere_and_own_mod_names_leave_the_text() {
        let t = "cannot open D:\\Steam Library\\dota 2 beta\\game\\pak01_dir.vpk: denied\n\
                 copied \"E:/mods/My Pudge.vpk\", then \\\\nas\\share\\x; done\n\
                 linux /home/misha/.local/share/x.vpk\n\
                 kept: https://dota2modmanager.com/a/b and crates/mm-core/src/x.rs:3\n\
                 installed My Pudge and My Pudge Arcana";
        let out = scrub_names(&scrub_paths(t), &["My Pudge".into(), "My Pudge Arcana".into()]);
        for gone in ["Steam Library", "pak01_dir", "E:/mods", "nas", "misha", "My Pudge"] {
            assert!(!out.contains(gone), "{gone} stayed in:\n{out}");
        }
        assert!(out.contains("<path>: denied"), "{out}");
        assert!(out.contains("https://dota2modmanager.com/a/b"), "a link is not a path");
        assert!(out.contains("crates/mm-core/src/x.rs:3"), "our source line stays");
        assert!(out.contains("installed <own mod> and <own mod>"), "{out}");
    }

    #[test]
    fn a_broken_file_reads_as_no_crashes() {
        let _serial = serial();
        let d = tmp("broken");
        std::fs::write(d.join(FILE), b"{not json").unwrap();
        assert!(read(&d).is_empty());
        record(&d, "4.1.0", "main", "x", "2026-12-02T10:00:00Z");
        assert_eq!(read(&d).len(), 1, "and is replaced by the next crash");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn native_exception_codes_map_to_names() {
        assert_eq!(exception_name(0xC000_0005), Some("access violation"));
        assert_eq!(exception_name(0xC000_00FD), Some("stack overflow"));
        assert_eq!(exception_name(0xC000_0409), Some("stack buffer overrun / fail-fast"));
        assert_eq!(exception_name(0x8000_0003), Some("breakpoint"));
        assert_eq!(exception_name(0xC000_001D), Some("illegal instruction"));
        assert_eq!(exception_name(0xE06D_7363), Some("C++ exception"));
        assert_eq!(exception_name(0x1234_5678), None);
    }

    #[test]
    fn native_text_formats_code_offset_and_strips_folders() {
        let av = native_text(0xC000_0005, r"C:\Users\x\AppData\Local\Programs\foo.dll", 0x1a2b);
        assert_eq!(av, "native exception 0xC0000005 (access violation) at foo.dll+0x1a2b");
        assert!(!av.contains('\\') && !av.contains(':'));

        let so = native_text(0xC000_00FD, "/opt/app/bar.dll", 0x40);
        assert_eq!(so, "native exception 0xC00000FD (stack overflow) at bar.dll+0x40");

        let unknown = native_text(0x1234_5678, "app.exe", 0x10);
        assert_eq!(unknown, "native exception 0x12345678 at app.exe+0x10");

        let empty = native_text(0x8000_0003, "", 0);
        assert_eq!(empty, "native exception 0x80000003 (breakpoint) at ?+0x0");
    }

    #[test]
    fn held_note_lock_does_not_block_recording() {
        let _serial = serial();
        let d = tmp("locked-note");
        let guard = NOTE.lock().unwrap();
        let text = native_text(0xC000_0005, "foo.dll", 0x10);
        record_with(&d, "4.1.0", "native", &text, "foo.dll+0x10", "2026-12-11T10:00:00Z");
        drop(guard);
        let list = read(&d);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0]["text"], text);
        let _ = std::fs::remove_dir_all(&d);
    }
}
