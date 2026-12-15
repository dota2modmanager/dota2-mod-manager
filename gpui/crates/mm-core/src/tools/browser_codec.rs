//! The codecs of the browser the system already has: the same encode.ts and song.ts the web window
//! runs, in Edge (every Windows has it) or Chrome and Chromium, with no window and a profile of its
//! own that is removed afterwards. The page and the user's file come from a server on 127.0.0.1
//! under a name nobody else knows, for one run; the browser is told to resolve no other address.
//! What a browser cannot read goes to ffmpeg (ffmpeg.rs).

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::i18n::t;

const LIMIT: Duration = Duration::from_secs(15 * 60);
/// No word from the page for this long: the browser did not start, or its page died.
const SILENCE: Duration = Duration::from_secs(120);
/// Ten minutes of 16-bit stereo, with room to spare.
const MAX_ANSWER: usize = 160 * 1024 * 1024;

const PAGE: &str = include_str!("codec/page.html");
const ENCODE: &str = include_str!("codec/encode.js");
const WEBM: &str = include_str!("codec/webm.js");
const SONG: &str = include_str!("codec/song.js");

/// The type a browser opens a file of this extension as; None for what it cannot read.
pub fn mime(ext: &str) -> Option<&'static str> {
    Some(match ext.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "bmp" => "image/bmp",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "gif" => "image/gif",
        "mp4" | "m4v" | "mov" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        _ => return None,
    })
}

/// Edge, then Chrome on Windows; a Chromium off PATH elsewhere.
pub fn find() -> Option<PathBuf> {
    if cfg!(windows) {
        let roots: Vec<PathBuf> =
            ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"].iter().filter_map(std::env::var_os).map(PathBuf::from).collect();
        return ["Microsoft/Edge/Application/msedge.exe", "Google/Chrome/Application/chrome.exe"]
            .iter()
            .flat_map(|exe| roots.iter().map(move |r| r.join(exe)))
            .find(|p| p.is_file());
    }
    let path = std::env::var_os("PATH")?;
    let dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
    ["chromium", "chromium-browser", "google-chrome", "google-chrome-stable", "microsoft-edge", "brave-browser"]
        .iter()
        .flat_map(|n| dirs.iter().map(move |d| d.join(n)))
        .find(|p| p.is_file())
}

#[derive(Debug)]
pub struct Made {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub seconds: f64,
}

enum Said {
    Alive,
    Progress(f64),
    Done(Made),
    Fail(String),
}

/// The page's error in the window's language: a key and its arguments (page.html), or plain text.
pub fn words(said: &str) -> String {
    let parsed = said.strip_prefix('\u{1}').and_then(|j| serde_json::from_str::<(String, Vec<String>)>(j).ok());
    match parsed {
        Some((key, args)) => t(&key, &args.into_iter().map(Value::from).collect::<Vec<_>>()),
        None => said.to_string(),
    }
}

struct Served {
    prefix: String,
    meta: String,
    src: PathBuf,
}

fn respond(sock: &mut TcpStream, status: &str, kind: &str, body: &[u8]) -> std::io::Result<()> {
    write!(sock, "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", body.len())?;
    sock.write_all(body)
}

fn serve(mut sock: TcpStream, what: &Served, tell: &Sender<Said>) -> std::io::Result<()> {
    sock.set_read_timeout(Some(Duration::from_secs(60)))?;
    let mut r = BufReader::new(sock.try_clone()?);
    let mut line = String::new();
    r.by_ref().take(8192).read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let (method, path) = (parts.next().unwrap_or("").to_string(), parts.next().unwrap_or("").to_string());
    let (mut length, mut clip) = (0usize, String::new());
    for _ in 0..100 {
        let mut h = String::new();
        if r.by_ref().take(16384).read_line(&mut h)? == 0 || h.trim().is_empty() {
            break;
        }
        let Some((k, v)) = h.split_once(':') else { continue };
        match k.trim().to_ascii_lowercase().as_str() {
            "content-length" => length = v.trim().parse().unwrap_or(0),
            "x-clip" => clip = v.trim().to_string(),
            _ => {}
        }
    }
    let Some(name) = path.strip_prefix(&what.prefix) else { return respond(&mut sock, "404 Not Found", "text/plain", b"") };
    let _ = tell.send(Said::Alive);
    const JS: &str = "text/javascript; charset=utf-8";
    match (method.as_str(), name) {
        ("GET", "") => respond(&mut sock, "200 OK", "text/html; charset=utf-8", PAGE.as_bytes()),
        ("GET", "encode.ts") => respond(&mut sock, "200 OK", JS, ENCODE.as_bytes()),
        ("GET", "webm.ts") => respond(&mut sock, "200 OK", JS, WEBM.as_bytes()),
        ("GET", "song.ts") => respond(&mut sock, "200 OK", JS, SONG.as_bytes()),
        ("GET", "meta") => respond(&mut sock, "200 OK", "application/json", what.meta.as_bytes()),
        ("GET", "src") => {
            let mut f = std::fs::File::open(&what.src)?;
            let n = f.metadata()?.len();
            write!(sock, "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {n}\r\nConnection: close\r\n\r\n")?;
            std::io::copy(&mut f, &mut sock).map(|_| ())
        }
        ("POST", _) if length <= MAX_ANSWER => {
            let mut body = vec![0u8; length];
            r.read_exact(&mut body)?;
            respond(&mut sock, "200 OK", "text/plain", b"")?;
            let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
            let said = match name {
                "progress" => Said::Progress(text(&body).parse().unwrap_or(0.)),
                "fail" => Said::Fail(text(&body)),
                "done" => {
                    let n: Vec<f64> = clip.split(',').map(|x| x.parse().unwrap_or(0.)).collect();
                    let at = |i: usize| n.get(i).copied().unwrap_or(0.);
                    Said::Done(Made { bytes: body, width: at(0) as u32, height: at(1) as u32, seconds: at(2) })
                }
                _ => Said::Alive,
            };
            let _ = tell.send(said);
            Ok(())
        }
        _ => respond(&mut sock, "404 Not Found", "text/plain", b""),
    }
}

/// The browser with every process of its own, and its folder, gone however the run ends.
struct Run {
    child: Child,
    dir: PathBuf,
}

impl Drop for Run {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let mut kill = Command::new("taskkill");
            kill.args(["/T", "/F", "/PID", &self.child.id().to_string()]).stdout(Stdio::null()).stderr(Stdio::null());
            let _ = kill.creation_flags(0x0800_0000).status();
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        // its last processes let go of the profile a moment later
        for _ in 0..20 {
            if std::fs::remove_dir_all(&self.dir).is_ok() || !self.dir.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

fn secret() -> String {
    (0..2).map(|i| { let mut h = RandomState::new().build_hasher(); h.write_u32(i); format!("{:016x}", h.finish()) }).collect()
}

/// `what` is "background" (encode.ts) or "song" (song.ts); `progress` hears a part from 0 to 1.
pub fn run(exe: &Path, work_root: &Path, what: &str, src: &Path, progress: &mut dyn FnMut(f64)) -> Result<Made, String> {
    let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = src.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    let Some(kind) = mime(&ext) else { return Err(t("Этот файл окно прочитать не смогло: {0}", &[json!(name)])) };
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let key = secret();
    let served = Arc::new(Served {
        prefix: format!("/{key}/"),
        meta: json!({ "what": what, "name": name, "type": kind }).to_string(),
        src: src.to_path_buf(),
    });
    let dir = work_root.join(format!("browser-{}", &key[..12]));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut cmd = Command::new(exe);
    cmd.arg(format!("--user-data-dir={}", dir.display()))
        .args([
            "--headless=new",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-extensions",
            "--disable-sync",
            "--disable-background-networking",
            "--disable-component-update",
            "--mute-audio",
            "--autoplay-policy=no-user-gesture-required",
            "--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1",
        ])
        .arg(format!("http://127.0.0.1:{port}/{key}/"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    crate::host_env::apply(&mut cmd);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let child = cmd.spawn().map_err(|e| {
        let _ = std::fs::remove_dir_all(&dir);
        e.to_string()
    })?;
    let _run = Run { child, dir };
    let (tx, rx) = channel();
    let (start, mut heard) = (Instant::now(), Instant::now());
    loop {
        while let Ok((sock, _)) = listener.accept() {
            let (served, tx) = (served.clone(), tx.clone());
            let _ = sock.set_nonblocking(false);
            std::thread::spawn(move || serve(sock, &served, &tx));
        }
        while let Ok(said) = rx.try_recv() {
            heard = Instant::now();
            match said {
                Said::Alive => {}
                Said::Progress(p) => progress(p.clamp(0., 1.)),
                Said::Done(made) => return Ok(made),
                Said::Fail(e) => return Err(words(&e)),
            }
        }
        if start.elapsed() > LIMIT || heard.elapsed() > SILENCE {
            return Err(t("Этот файл окно прочитать не смогло: {0}", &[json!(name)]));
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pages_error_is_a_key_with_its_arguments_or_plain_text() {
        assert_eq!(words("boom"), "boom");
        assert!(words("\u{1}[\"Этот файл окно прочитать не смогло: {0}\",[\"a.mp4\"]]").contains("a.mp4"));
    }

    #[test]
    fn what_a_browser_cannot_read_is_left_to_ffmpeg() {
        assert_eq!(mime("MP4"), Some("video/mp4"));
        assert_eq!(mime("avi"), None);
        assert_eq!(mime("wma"), None);
    }

    /// Runs the real browser over MM_CODEC_FILES (what=path, ';' between) into MM_CODEC_OUT.
    #[test]
    #[ignore]
    fn the_systems_browser_encodes() {
        let exe = find().expect("a browser");
        let out = PathBuf::from(std::env::var("MM_CODEC_OUT").unwrap());
        for (i, one) in std::env::var("MM_CODEC_FILES").unwrap().split(';').enumerate() {
            let (what, path) = one.split_once('=').unwrap();
            let (at, mut steps) = (Instant::now(), 0);
            let made = run(&exe, &out.join("work"), what, Path::new(path), &mut |_| steps += 1);
            match made {
                Ok(m) => {
                    println!("{path}: {} bytes {}x{} {}s, {steps} steps, took {:?}", m.bytes.len(), m.width, m.height, m.seconds, at.elapsed());
                    std::fs::write(out.join(format!("{i}.{}", if what == "song" { "wav" } else { "webm" })), m.bytes).unwrap();
                }
                Err(e) => println!("{path}: ERROR {e}, took {:?}", at.elapsed()),
            }
        }
        println!("left: {:?}", std::fs::read_dir(out.join("work")).map(|d| d.count()));
    }
}
