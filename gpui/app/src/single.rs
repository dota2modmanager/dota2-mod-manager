//! One running copy for one data folder. The first holds a lock file in it and listens; a second
//! hands over what it was started with (a link, a preset file, the uninstaller's flag) and goes.
//! Copies on different data folders (MM_GPUI_USER_DATA, a portable one beside an installed one) do
//! not see each other.
//!
//! What arrives was sent by a program of the same user and is trusted no further than a link
//! clicked in a browser: its size is limited, and only owner_links reads a link out of it.
//!
//! The Electron app (5.x) keeps the same data folder and must not run beside this one either: both
//! would write one settings.json and one library. Chromium marks a running copy there, and that
//! mark is read here, and on Windows held here too, so an Electron copy started later goes away.

use std::fs::{File, TryLockError};
use std::io::{Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

const LOCK_FILE: &str = "instance.lock";
/// The longest message taken: Windows' longest command line, three bytes a character, and room.
const MAX_MESSAGE: usize = 256 * 1024;
/// How long one side waits for the other in the middle of a hand-over.
const ANSWER_WAIT: Duration = Duration::from_secs(5);
const TRY_EVERY: Duration = Duration::from_millis(100);
const TAKEN: u8 = b'+';

/// Who holds the data folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holder {
    /// another copy of this program
    Copy,
    /// the Electron app
    Electron,
}

/// The folder is this process's for as long as this lives.
pub struct Held {
    _lock: Option<File>,
    #[cfg(windows)]
    _chromium: Option<File>,
}

pub enum Start {
    /// this copy is the one that runs
    First(Held),
    /// the running copy has the command line, and this one goes
    HandedOver,
    /// somebody holds the folder and did not let go or answer in time
    Open(Holder),
}

/// The data folder taken, or who has it.
pub fn hold(data: &Path) -> Result<Held, Holder> {
    let _ = std::fs::create_dir_all(data);
    let lock = match File::options().write(true).create(true).truncate(false).open(data.join(LOCK_FILE)) {
        Ok(f) => match f.try_lock() {
            Ok(()) => Some(f),
            Err(TryLockError::WouldBlock) => return Err(Holder::Copy),
            // a file system without locks: the app opens all the same, as it did before there were any
            Err(TryLockError::Error(_)) => None,
        },
        Err(_) => None,
    };
    #[cfg(windows)]
    {
        Ok(Held { _lock: lock, _chromium: chromium::hold(data)? })
    }
    #[cfg(not(windows))]
    {
        if chromium::running(data) {
            return Err(Holder::Electron);
        }
        Ok(Held { _lock: lock })
    }
}

/// The folder taken, or the command line handed to the copy that has it. The uninstaller's run
/// (`takes_over`) has the other copy quit and waits for that instead of going itself.
pub fn start(data: &Path, argv: &[String], takes_over: bool, patience: Duration) -> Start {
    let until = Instant::now() + patience;
    let mut told = false;
    loop {
        let holder = match hold(data) {
            Ok(held) => return Start::First(held),
            Err(holder) => holder,
        };
        // a copy that is only just starting does not listen yet, so this is tried again
        if holder == Holder::Copy && !told && road::connect(data).is_some_and(|c| hand_over(c, argv)) {
            if !takes_over {
                return Start::HandedOver;
            }
            told = true;
        }
        if Instant::now() >= until {
            return Start::Open(holder);
        }
        std::thread::sleep(TRY_EVERY);
    }
}

/// What a second copy sends of its command line: the program, the flags the first one acts on, and
/// the one link or preset file.
pub fn to_send(argv: &[String]) -> Vec<String> {
    let flags = argv.iter().skip(1).filter(|a| *a == "--uninstall" || *a == mm_core::tray::BACKGROUND_ARG);
    argv.first().into_iter().chain(flags).cloned().chain(mm_core::owner_links::first(argv)).collect()
}

/// Sends on a thread of its own: a copy that hangs must not hang this one as well.
fn hand_over(conn: road::Conn, argv: &[String]) -> bool {
    let argv = to_send(argv);
    let (tx, rx) = std::sync::mpsc::channel();
    let sent = std::thread::Builder::new().name("hand-over".into()).spawn(move || {
        let _ = tx.send(send(conn, &argv).is_ok());
    });
    sent.is_ok() && rx.recv_timeout(ANSWER_WAIT).unwrap_or(false)
}

/// One message: its length in four bytes, then a JSON array of strings; the answer is one byte.
fn send(mut to: impl Read + Write, argv: &[String]) -> std::io::Result<()> {
    let text = serde_json::to_vec(argv)?;
    if text.len() > MAX_MESSAGE {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    to.write_all(&(text.len() as u32).to_le_bytes())?;
    to.write_all(&text)?;
    let mut answer = [0u8];
    to.read_exact(&mut answer)?;
    if answer[0] == TAKEN { Ok(()) } else { Err(std::io::ErrorKind::InvalidData.into()) }
}

/// A message read whole, or None for anything that is not one.
fn receive(mut from: impl Read) -> Option<Vec<String>> {
    let mut len = [0u8; 4];
    from.read_exact(&mut len).ok()?;
    let len = u32::from_le_bytes(len) as usize;
    if len > MAX_MESSAGE {
        return None;
    }
    // grown as it arrives, not by what the sender said
    let mut text = Vec::new();
    from.take(len as u64).read_to_end(&mut text).ok()?;
    if text.len() != len {
        return None;
    }
    serde_json::from_slice(&text).ok()
}

/// From here on later copies are heard: `each` gets the command line of every one, on a thread.
pub fn listen(data: &Path, each: fn(Vec<String>)) {
    let data = data.to_path_buf();
    let spawned = std::thread::Builder::new().name("second-copies".into()).spawn(move || {
        let heard = road::listen(&data, |mut conn| {
            let _ = std::thread::Builder::new().name("second-copy".into()).spawn(move || {
                if let Some(argv) = receive(&mut conn) {
                    road::answer(conn, TAKEN);
                    each(argv);
                }
            });
        });
        if let Err(e) = heard {
            log::warn!("a second copy cannot be heard: {e}");
        }
    });
    if let Err(e) = spawned {
        log::warn!("no thread to hear a second copy on: {e}");
    }
}

/// A named pipe. Windows gives it the user's own rights: others may not write to it, and
/// PIPE_REJECT_REMOTE_CLIENTS keeps the network out.
#[cfg(windows)]
mod road {
    use std::ffi::c_void;
    use std::fs::File;
    use std::io::Write;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::{FromRawHandle, RawHandle};
    use std::path::Path;

    pub type Conn = File;

    const PIPE_ACCESS_DUPLEX: u32 = 3;
    const FILE_FLAG_FIRST_PIPE_INSTANCE: u32 = 0x0008_0000;
    const PIPE_REJECT_REMOTE_CLIENTS: u32 = 8;
    const PIPE_UNLIMITED_INSTANCES: u32 = 255;
    const BUFFER: u32 = 64 * 1024;
    const ERROR_PIPE_CONNECTED: i32 = 535;
    const SECURITY_IDENTIFICATION: u32 = 0x0001_0000;
    const ASFW_ANY: u32 = u32::MAX;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateNamedPipeW(name: *const u16, open: u32, mode: u32, instances: u32, out: u32, into: u32, wait: u32, security: *const c_void) -> RawHandle;
        fn ConnectNamedPipe(pipe: RawHandle, overlapped: *mut c_void) -> i32;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn AllowSetForegroundWindow(process: u32) -> i32;
    }

    /// The pipe's name: the data folder's real path, hashed, since pipes have no folders.
    pub fn name(data: &Path) -> String {
        use sha2::{Digest, Sha256};
        let real = std::fs::canonicalize(data).unwrap_or_else(|_| data.to_path_buf());
        let hash = Sha256::digest(real.to_string_lossy().to_lowercase().as_bytes());
        let key: String = hash[..16].iter().map(|b| format!("{b:02x}")).collect();
        format!(r"\\.\pipe\{}-{key}", crate::APP_ID)
    }

    pub fn connect(data: &Path) -> Option<Conn> {
        // SECURITY_IDENTIFICATION: whoever listens learns who called and cannot act as them
        let conn = File::options().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION).open(name(data)).ok()?;
        // Windows lets only the program the person just started bring a window forward: passed on
        // SAFETY: takes a number and touches no memory
        unsafe { AllowSetForegroundWindow(ASFW_ANY) };
        Some(conn)
    }

    pub fn listen(data: &Path, mut each: impl FnMut(Conn)) -> std::io::Result<()> {
        let name: Vec<u16> = name(data).encode_utf16().chain(Some(0)).collect();
        let mut first = FILE_FLAG_FIRST_PIPE_INSTANCE;
        loop {
            // SAFETY: the name is a live, null-terminated string; no security descriptor is given
            let pipe = unsafe {
                CreateNamedPipeW(name.as_ptr(), PIPE_ACCESS_DUPLEX | first, PIPE_REJECT_REMOTE_CLIENTS, PIPE_UNLIMITED_INSTANCES, BUFFER, BUFFER, 0, std::ptr::null())
            };
            if pipe as isize == -1 {
                return Err(std::io::Error::last_os_error());
            }
            first = 0;
            // SAFETY: a handle made above and owned by nobody else
            let conn = unsafe { File::from_raw_handle(pipe) };
            // SAFETY: the pipe is alive in `conn`; a synchronous wait takes no overlapped
            let connected = unsafe { ConnectNamedPipe(pipe, std::ptr::null_mut()) } != 0
                || std::io::Error::last_os_error().raw_os_error() == Some(ERROR_PIPE_CONNECTED);
            if connected {
                each(conn);
            }
        }
    }

    pub fn answer(mut conn: Conn, byte: u8) {
        let _ = conn.write_all(&[byte]);
        // closing a pipe drops what the other end has not read yet; this waits until it has
        let _ = conn.sync_all();
    }
}

/// A socket in the data folder, only the user's own.
#[cfg(unix)]
mod road {
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::Path;

    pub type Conn = UnixStream;

    const SOCKET: &str = "instance.sock";

    fn timed(conn: UnixStream) -> Option<Conn> {
        conn.set_read_timeout(Some(super::ANSWER_WAIT)).ok()?;
        conn.set_write_timeout(Some(super::ANSWER_WAIT)).ok()?;
        Some(conn)
    }

    pub fn connect(data: &Path) -> Option<Conn> {
        UnixStream::connect(data.join(SOCKET)).ok().and_then(timed)
    }

    pub fn listen(data: &Path, mut each: impl FnMut(Conn)) -> std::io::Result<()> {
        let file = data.join(SOCKET);
        // left by a copy that died: this one holds the lock, so nobody listens on it
        let _ = std::fs::remove_file(&file);
        let listener = UnixListener::bind(&file)?;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600))?;
        for conn in listener.incoming() {
            match conn {
                Ok(conn) => {
                    if let Some(conn) = timed(conn) {
                        each(conn);
                    }
                }
                // out of file handles, say: not a loop that spins
                Err(_) => std::thread::sleep(super::TRY_EVERY),
            }
        }
        Ok(())
    }

    pub fn answer(mut conn: Conn, byte: u8) {
        let _ = conn.write_all(&[byte]);
    }
}

/// Chromium's own mark of a running copy (process_singleton_win.cc, process_singleton_posix.cc).
mod chromium {
    use std::path::Path;

    /// On Windows, `lockfile` in the data folder: open for writing for as long as the copy lives,
    /// shared for reading only, and deleted when it closes. Opened here the same way: refused while
    /// Electron has it, and an Electron copy started later is refused in turn and quits. One that a
    /// power cut left behind opens like any file.
    #[cfg(windows)]
    pub fn hold(data: &Path) -> Result<Option<std::fs::File>, super::Holder> {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
        const ERROR_SHARING_VIOLATION: i32 = 32;
        let file = std::fs::File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
            .open(data.join("lockfile"));
        match file {
            Ok(f) => Ok(Some(f)),
            Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION) => Err(super::Holder::Electron),
            Err(_) => Ok(None),
        }
    }

    /// Elsewhere, `SingletonSocket`: a link to a socket the copy listens on. The link outlives a
    /// copy that died, and then nobody answers.
    #[cfg(unix)]
    pub fn running(data: &Path) -> bool {
        std::os::unix::net::UnixStream::connect(data.join("SingletonSocket")).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn argv(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    struct Dir(std::path::PathBuf);
    impl Dir {
        fn new(name: &str) -> Dir {
            let dir = std::env::temp_dir().join(format!("mm-single-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Dir(dir)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_the_link_and_the_flags_that_matter_are_sent() {
        let line = argv(&["app.exe", "--write-jail=C:/x", "--background", "d2mm://mod/a/b", "d2mm://mod/c/d"]);
        assert_eq!(to_send(&line), argv(&["app.exe", "--background", "d2mm://mod/a/b"]));
        assert_eq!(to_send(&argv(&["app.exe", "--uninstall"])), argv(&["app.exe", "--uninstall"]));
        assert_eq!(to_send(&argv(&["app.exe", "https://example.com"])), argv(&["app.exe"]));
    }

    #[test]
    fn a_message_is_read_whole_and_anything_else_is_refused() {
        let framed = |len: u32, body: &[u8]| [&len.to_le_bytes()[..], body].concat();
        let body = br#"["app","d2mm://mod/a/b"]"#;
        assert_eq!(receive(&framed(body.len() as u32, body)[..]), Some(argv(&["app", "d2mm://mod/a/b"])));
        assert_eq!(receive(&framed(body.len() as u32 + 1, body)[..]), None, "cut short");
        assert_eq!(receive(&framed(u32::MAX, body)[..]), None, "longer than is taken");
        assert_eq!(receive(&framed(3, b"{}!")[..]), None, "not a list of strings");
        assert_eq!(receive(&b"\x01"[..]), None);
    }

    #[test]
    fn the_folder_has_one_holder_until_it_lets_go() {
        let dir = Dir::new("hold");
        let held = hold(&dir.0).expect("free");
        assert_eq!(hold(&dir.0).err(), Some(Holder::Copy));
        let other = Dir::new("hold-other");
        assert!(hold(&other.0).is_ok(), "another data folder is another app");
        drop(held);
        assert!(hold(&dir.0).is_ok());
    }

    #[test]
    fn a_second_copy_hands_its_link_to_the_first() {
        static HEARD: Mutex<Vec<Vec<String>>> = Mutex::new(Vec::new());
        let dir = Dir::new("road");
        let _held = hold(&dir.0).expect("free");
        listen(&dir.0, |a| HEARD.lock().unwrap().push(a));
        for link in ["d2mm://mod/heroes/One", "d2mm://mod/heroes/Two"] {
            let line = argv(&["app", link]);
            assert!(matches!(start(&dir.0, &line, false, Duration::from_secs(10)), Start::HandedOver));
        }
        let until = Instant::now() + Duration::from_secs(5);
        while HEARD.lock().unwrap().len() < 2 && Instant::now() < until {
            std::thread::sleep(TRY_EVERY);
        }
        let mut heard = HEARD.lock().unwrap().clone();
        heard.sort();
        assert_eq!(heard, [argv(&["app", "d2mm://mod/heroes/One"]), argv(&["app", "d2mm://mod/heroes/Two"])]);
        // the uninstaller's run waits for the folder, which this copy never lets go of
        let line = argv(&["app", "--uninstall"]);
        assert!(matches!(start(&dir.0, &line, true, Duration::from_millis(300)), Start::Open(Holder::Copy)));
    }

    /// The file as Chromium opens it, held by somebody else and then left behind.
    #[cfg(windows)]
    #[test]
    fn electrons_lock_is_seen_while_it_is_held_and_a_stale_one_is_not() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = Dir::new("electron");
        let mark = dir.0.join("lockfile");
        let electron = File::options().write(true).create(true).truncate(true).share_mode(1).open(&mark).unwrap();
        assert_eq!(hold(&dir.0).err(), Some(Holder::Electron));
        drop(electron);
        assert!(mark.exists());
        let held = hold(&dir.0).expect("a stale mark holds nobody back");
        // and an Electron copy started now cannot take it
        assert!(File::options().write(true).create(true).truncate(true).share_mode(1).open(&mark).is_err());
        drop(held);
        assert!(!mark.exists(), "gone with the copy that held it");
    }

    #[cfg(unix)]
    #[test]
    fn electrons_socket_is_seen_while_somebody_listens() {
        let dir = Dir::new("electron");
        let socket = dir.0.join("real.sock");
        let electron = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        std::os::unix::fs::symlink(&socket, dir.0.join("SingletonSocket")).unwrap();
        assert_eq!(hold(&dir.0).err(), Some(Holder::Electron));
        drop(electron);
        assert!(hold(&dir.0).is_ok(), "a dead copy's link holds nobody back");
    }
}
