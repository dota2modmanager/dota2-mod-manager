//! The network under the updater: a text, or a build brought to disk and checked.
//!
//! It is not net_fetch.rs's `Net`, though it takes its TLS, its waits and the user's proxy. `Net`
//! goes through the public GitHub proxies, follows a redirect anywhere, checks a SHA-256 and
//! cannot be stopped. An update comes from the project's own two places only, every redirect is
//! held to their hosts (update_feed.rs `Places`), the feeds publish a SHA-512, and the program may
//! be closed halfway.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use sha2::{Digest, Sha512};

use crate::net_fetch::Timing;
use crate::update_feed::{From, Places};

/// A feed is under a kilobyte, GitHub's list of releases with their notes some hundred.
const LARGEST_TEXT: usize = 8 * 1024 * 1024;
const REDIRECTS: usize = 5;
/// How many times in a row a line that drops is picked up; one that brought [`MOVING`] starts the
/// count again.
const RESUME_TRIES: u32 = 5;
const MOVING: u64 = 256 * 1024;
/// How often a wait looks whether it is still wanted.
const LOOK: Duration = Duration::from_millis(50);

/// Told to stop, a request or a download ends at its next look.
#[derive(Clone, Default)]
pub struct Stop(Arc<AtomicBool>);

impl Stop {
    pub fn set(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn is_set(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// How long is waited for what. A test's are short.
#[derive(Debug, Clone, Copy)]
pub struct Waits {
    /// an answer's start
    pub head: Duration,
    /// a body's silence
    pub idle: Duration,
    /// before a broken download is picked up
    pub pause: Duration,
}

impl Default for Waits {
    fn default() -> Waits {
        let t = Timing::default();
        Waits {
            head: Duration::from_millis(t.head_ms),
            idle: Duration::from_millis(t.idle_ms),
            pause: Duration::from_secs(1),
        }
    }
}

/// What a request's own thread hands over.
enum Piece {
    /// the status, and where a partial answer starts
    Head(u16, Option<u64>),
    Bytes(Vec<u8>),
    End,
}

/// Why a file did not come: a line that broke may be picked up, a refusal may not.
enum Trouble {
    Broke(String),
    Refused(String),
}

/// One feed's hosts, through the user's proxy.
pub struct Client {
    places: Arc<Places>,
    from: From,
    agent: ureq::Agent,
    waits: Waits,
    stop: Stop,
}

impl Client {
    pub fn new(places: Arc<Places>, from: From, proxy: Option<&str>, waits: Waits, stop: Stop) -> Client {
        let head = Some(waits.head);
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            // each one is looked at before it is followed (`open`)
            .max_redirects(0)
            .timeout_resolve(head)
            .timeout_connect(head)
            .timeout_send_request(head)
            .timeout_recv_response(head)
            // also what ends the request's thread once nobody waits for it
            .timeout_per_read(Some(waits.idle))
            .tls_config(crate::net_fetch::tls())
            // None is a direct connection: the environment's proxy is not asked, as `Net` does not
            .proxy(proxy.and_then(|p| ureq::Proxy::new(p).ok()))
            .build()
            .into();
        Client { places, from, agent, waits, stop }
    }

    /// Ask for `url` from byte `at` on, on a thread of its own, so a silent server never holds the
    /// caller. The thread ends when the receiver is gone or after a silence of `waits.idle`.
    fn open(&self, url: &str, accept: &str, at: u64) -> Result<mpsc::Receiver<Result<Piece, String>>, String> {
        let (tx, rx) = mpsc::sync_channel(4);
        let (places, from, agent) = (self.places.clone(), self.from, self.agent.clone());
        let (url, accept) = (url.to_string(), accept.to_string());
        let work = move || {
            let answer = follow(&places, from, &agent, &url, &accept, at);
            let mut body = match answer {
                Ok((head, body)) => {
                    if tx.send(Ok(head)).is_err() {
                        return;
                    }
                    body
                }
                Err(e) => {
                    let _ = tx.send(Err(e));
                    return;
                }
            };
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                let piece = match body.read(&mut buf) {
                    Ok(0) => Ok(Piece::End),
                    Ok(n) => Ok(Piece::Bytes(buf[..n].to_vec())),
                    Err(e) => Err(e.to_string()),
                };
                let last = !matches!(piece, Ok(Piece::Bytes(_)));
                if tx.send(piece).is_err() || last {
                    return;
                }
            }
        };
        std::thread::Builder::new().name("update-net".into()).spawn(work).map_err(|e| e.to_string())?;
        Ok(rx)
    }

    /// The next piece, or an error once stopped.
    fn next(&self, rx: &mpsc::Receiver<Result<Piece, String>>) -> Result<Piece, String> {
        loop {
            if self.stop.is_set() {
                return Err("stopped".into());
            }
            match rx.recv_timeout(LOOK) {
                Ok(piece) => return piece,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err("the connection was lost".into()),
            }
        }
    }

    pub fn text(&self, url: &str, accept: &str) -> Result<String, String> {
        let rx = self.open(url, accept, 0)?;
        let mut out = Vec::new();
        loop {
            match self.next(&rx).map_err(|e| format!("{url}: {e}"))? {
                Piece::Head(200, _) => {}
                Piece::Head(status, _) => return Err(format!("HTTP {status} for {url}")),
                Piece::Bytes(b) if out.len() + b.len() > LARGEST_TEXT => return Err(format!("{url} is too long")),
                Piece::Bytes(b) => out.extend(b),
                Piece::End => return String::from_utf8(out).map_err(|_| format!("{url} is not text")),
            }
        }
    }

    /// Bring a build to `dest` through `dest.part`, picking up what an earlier run left there. The
    /// file appears under its own name only with the size and the sum the feed published.
    pub fn download(
        &self,
        url: &str,
        dest: &Path,
        size: u64,
        sha512: &[u8],
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<(), String> {
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let part = part_of(dest);
        let len = || std::fs::metadata(&part).map_or(0, |m| m.len());
        let mut left_over = len() > 0;
        let mut tries = 0;
        loop {
            let have = len();
            if have != size {
                match self.fill(url, &part, have, size, progress) {
                    Ok(()) => {}
                    Err(Trouble::Refused(e)) => return Err(e),
                    Err(Trouble::Broke(e)) => {
                        let gained = len().saturating_sub(have);
                        tries = if gained >= MOVING { 0 } else { tries + 1 };
                        if gained == 0 || tries > RESUME_TRIES || self.stop.is_set() {
                            return Err(format!("{url}: {e}"));
                        }
                        self.pause();
                        continue;
                    }
                }
            }
            let sum = File::open(&part).and_then(|mut f| sha512_of(&mut f)).map_err(|e| e.to_string())?;
            if sum != sha512 {
                let _ = std::fs::remove_file(&part);
                // the start may be another build's under the same version: once more, from nothing
                if std::mem::take(&mut left_over) {
                    continue;
                }
                return Err(format!("checksum mismatch for {url}"));
            }
            return while_held(|| std::fs::rename(&part, dest)).map_err(|e| format!("{}: {e}", dest.display()));
        }
    }

    /// One request's worth of the file, appended to what is there.
    fn fill(
        &self,
        url: &str,
        part: &Path,
        have: u64,
        size: u64,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<(), Trouble> {
        let disk = |e: std::io::Error| Trouble::Refused(format!("{}: {e}", part.display()));
        let have = if have > size { 0 } else { have };
        let rx = self.open(url, "*/*", have).map_err(Trouble::Refused)?;
        let mut at = match self.next(&rx).map_err(Trouble::Broke)? {
            Piece::Head(206, Some(start)) if start == have => have,
            // the server does not resume: the whole file is coming
            Piece::Head(200, _) => 0,
            Piece::Head(status, _) => {
                // it has another idea of the file than the one half here
                if matches!(status, 206 | 416) {
                    let _ = std::fs::remove_file(part);
                }
                return Err(Trouble::Refused(format!("HTTP {status} for {url}")));
            }
            _ => return Err(Trouble::Broke("no answer".into())),
        };
        let mut out = while_held(|| {
            std::fs::OpenOptions::new().create(true).write(true).append(at > 0).truncate(at == 0).open(part)
        })
        .map_err(disk)?;
        loop {
            match self.next(&rx).map_err(Trouble::Broke)? {
                Piece::Bytes(b) => {
                    at += b.len() as u64;
                    if at > size {
                        drop(out);
                        let _ = std::fs::remove_file(part);
                        return Err(Trouble::Refused(format!("{url} is longer than its feed says")));
                    }
                    out.write_all(&b).map_err(disk)?;
                    progress(at, size);
                }
                Piece::End if at == size => return out.sync_all().map_err(disk),
                _ => return Err(Trouble::Broke(format!("ended at {at} bytes of {size}"))),
            }
        }
    }

    fn pause(&self) {
        let until = std::time::Instant::now() + self.waits.pause;
        while std::time::Instant::now() < until && !self.stop.is_set() {
            std::thread::sleep(LOOK.min(self.waits.pause));
        }
    }
}

/// The answer at the end of the redirects, each of them to a host this feed may use.
fn follow(
    places: &Places,
    from: From,
    agent: &ureq::Agent,
    url: &str,
    accept: &str,
    at: u64,
) -> Result<(Piece, impl Read), String> {
    let not_ours = |url: &str| format!("{} is not an address updates come from", crate::js::slice_utf16(url, 200));
    let mut url = places.allowed(from, url).ok_or_else(|| not_ours(url))?;
    for _ in 0..=REDIRECTS {
        // a packed body would make nonsense of the byte ranges
        let mut req = agent.get(url.as_str()).header("accept", accept).header("accept-encoding", "identity");
        if at > 0 {
            req = req.header("range", format!("bytes={at}-"));
        }
        let res = req.call().map_err(|e| e.to_string())?;
        let status = res.status().as_u16();
        let header = |name: &str| res.headers().get(name).and_then(|v| v.to_str().ok());
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let to = header("location").and_then(|l| url.join(l).ok()).ok_or("a redirect to nowhere")?;
            url = places.allowed(from, to.as_str()).ok_or_else(|| not_ours(to.as_str()))?;
            continue;
        }
        let start = header("content-range")
            .and_then(|v| v.strip_prefix("bytes ")?.split('-').next()?.trim().parse().ok());
        return Ok((Piece::Head(status, start), res.into_body().into_reader()));
    }
    Err("too many redirects".into())
}

/// Where a download is kept until it is whole.
pub fn part_of(dest: &Path) -> PathBuf {
    let mut s = dest.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

pub fn sha512_of(from: &mut dyn Read) -> std::io::Result<Vec<u8>> {
    let mut h = Sha512::new();
    let mut buf = vec![0; 1 << 16];
    loop {
        let n = from.read(&mut buf)?;
        if n == 0 {
            return Ok(h.finalize().to_vec());
        }
        h.update(&buf[..n]);
    }
}

/// `f` again for about a second while an antivirus holds the file that has just been written.
pub fn while_held<T>(mut f: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let held = |e: &std::io::Error| {
        cfg!(windows)
            && (matches!(e.raw_os_error(), Some(32) | Some(33)) || e.kind() == std::io::ErrorKind::PermissionDenied)
    };
    let mut tries = 0;
    loop {
        match f() {
            Err(e) if held(&e) && tries < 4 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(250));
            }
            r => return r,
        }
    }
}

/// A server on this machine for the updater's tests.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use std::net::{TcpListener, TcpStream};
    use std::sync::Mutex;

    pub struct Reply {
        pub status: u16,
        pub headers: Vec<(String, String)>,
        pub body: Vec<u8>,
        /// send this much of the body, then hang up, or go silent
        pub cut: Option<usize>,
        pub silent: bool,
    }

    impl Reply {
        pub fn new(status: u16, body: impl Into<Vec<u8>>) -> Reply {
            Reply { status, headers: vec![], body: body.into(), cut: None, silent: false }
        }
        pub fn to(url: &str) -> Reply {
            Reply { headers: vec![("Location".into(), url.into())], ..Reply::new(302, "") }
        }
        /// The file from byte `at` on, as a server that resumes answers.
        pub fn file(all: &[u8], at: u64) -> Reply {
            if at == 0 {
                return Reply::new(200, all);
            }
            let range = format!("bytes {at}-{}/{}", all.len() - 1, all.len());
            Reply { headers: vec![("Content-Range".into(), range)], ..Reply::new(206, &all[at as usize..]) }
        }
    }

    type Answers = dyn Fn(&str, u64) -> Reply + Send + Sync;

    pub struct Server {
        pub url: String,
        hits: Arc<Mutex<Vec<String>>>,
    }

    impl Server {
        /// `answer` is given the path and the byte asked from.
        pub fn start(answer: impl Fn(&str, u64) -> Reply + Send + Sync + 'static) -> Server {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}", listener.local_addr().unwrap());
            let hits = Arc::new(Mutex::new(Vec::new()));
            let (seen, answer): (_, Arc<Answers>) = (hits.clone(), Arc::new(answer));
            std::thread::spawn(move || {
                for sock in listener.incoming().flatten() {
                    let (seen, answer) = (seen.clone(), answer.clone());
                    std::thread::spawn(move || serve(sock, &seen, &*answer));
                }
            });
            Server { url, hits }
        }

        /// How often a path ending so was asked for.
        pub fn hits(&self, end: &str) -> usize {
            self.hits.lock().unwrap().iter().filter(|p| p.ends_with(end)).count()
        }
    }

    fn serve(mut sock: TcpStream, seen: &Mutex<Vec<String>>, answer: &Answers) {
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            match sock.read(&mut byte) {
                Ok(1) => head.push(byte[0]),
                _ => return,
            }
        }
        let head = String::from_utf8_lossy(&head).to_string();
        let path = head.split(' ').nth(1).unwrap_or("").to_string();
        let at = head
            .lines()
            .find_map(|l| l.to_ascii_lowercase().strip_prefix("range: bytes=").map(str::to_string))
            .and_then(|r| r.trim_end_matches('-').parse().ok())
            .unwrap_or(0);
        seen.lock().unwrap().push(path.clone());
        let r = answer(&path, at);
        let mut out = format!("HTTP/1.1 {} X\r\nContent-Length: {}\r\nConnection: close\r\n", r.status, r.body.len());
        for (k, v) in &r.headers {
            out.push_str(&format!("{k}: {v}\r\n"));
        }
        out.push_str("\r\n");
        let _ = sock.write_all(out.as_bytes());
        let _ = sock.write_all(&r.body[..r.cut.unwrap_or(r.body.len())]);
        let _ = sock.flush();
        if r.silent {
            std::thread::sleep(Duration::from_secs(20));
        }
    }

    pub fn quick() -> Waits {
        Waits { head: Duration::from_secs(5), idle: Duration::from_secs(10), pause: Duration::from_millis(10) }
    }

    pub fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mm-{name}-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    pub fn bytes(n: u32) -> Vec<u8> {
        (0..n).map(|i| (i % 251) as u8).collect()
    }

    pub fn sum(b: &[u8]) -> Vec<u8> {
        sha512_of(&mut &b[..]).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;

    fn client(s: &Server, stop: &Stop) -> Client {
        Client::new(Arc::new(Places::on(&s.url)), From::Mirror, None, quick(), stop.clone())
    }

    fn fetch(s: &Server, dest: &Path, file: &[u8]) -> Result<(), String> {
        let url = format!("{}/updates/a.exe", s.url);
        client(s, &Stop::default()).download(&url, dest, file.len() as u64, &sum(file), &mut |_, _| {})
    }

    #[test]
    fn a_download_that_breaks_off_goes_on_from_where_it_stopped() {
        let file = bytes(300_000);
        let all = file.clone();
        let s = Server::start(move |_, at| match at {
            0 => Reply { cut: Some(100_000), ..Reply::file(&all, 0) },
            _ => Reply::file(&all, at),
        });
        let dir = temp("update-http");
        let dest = dir.join("a.exe");
        let mut last = (0, 0);
        client(&s, &Stop::default())
            .download(&format!("{}/a.exe", s.url), &dest, 300_000, &sum(&file), &mut |a, b| last = (a, b))
            .unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), file);
        assert_eq!(last, (300_000, 300_000));
        assert_eq!(s.hits("a.exe"), 2);
        assert!(!part_of(&dest).exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn what_an_earlier_run_left_is_used_and_another_builds_start_is_thrown_away() {
        let file = bytes(50_000);
        let all = file.clone();
        let s = Server::start(move |_, at| Reply::file(&all, at));
        let dir = temp("update-http");
        let dest = dir.join("a.exe");
        std::fs::write(part_of(&dest), &file[..20_000]).unwrap();
        fetch(&s, &dest, &file).unwrap();
        assert_eq!(s.hits("a.exe"), 1);
        assert_eq!(std::fs::read(&dest).unwrap(), file);
        // the same length to go, other bytes: the sum tells, and the second go starts from nothing
        std::fs::write(part_of(&dest), vec![0; 20_000]).unwrap();
        fetch(&s, &dest, &file).unwrap();
        assert_eq!(s.hits("a.exe"), 3);
        assert_eq!(std::fs::read(&dest).unwrap(), file);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_wrong_sum_or_a_wrong_length_leaves_no_file() {
        let file = bytes(10_000);
        for served in [vec![1u8; 10_000], bytes(10_001), bytes(9_000)] {
            let s = Server::start(move |_, at| match at {
                0 => Reply::new(200, served.clone()),
                _ => Reply::new(416, ""),
            });
            let dir = temp("update-http");
            let dest = dir.join("a.exe");
            assert!(fetch(&s, &dest, &file).is_err());
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn a_redirect_is_followed_only_to_a_host_of_the_feed() {
        let elsewhere = Server::start(|_, _| Reply::new(200, "evil"));
        let away = format!("{}/x", elsewhere.url);
        let s = Server::start(move |path, _| match path {
            "/ours" => Reply::to("/there"),
            "/away" => Reply::to(&away),
            "/round" => Reply::to("/round"),
            _ => Reply::new(200, "ours"),
        });
        let c = client(&s, &Stop::default());
        assert_eq!(c.text(&format!("{}/ours", s.url), "*/*").unwrap(), "ours");
        let e = c.text(&format!("{}/away", s.url), "*/*").unwrap_err();
        assert!(e.contains("not an address"), "{e}");
        assert_eq!(elsewhere.hits(""), 0);
        assert!(c.text(&format!("{}/round", s.url), "*/*").is_err());
    }

    #[test]
    fn a_stopped_download_ends_at_once_on_a_silent_server_and_keeps_its_part() {
        let file = bytes(300_000);
        let all = file.clone();
        let s = Server::start(move |_, _| Reply { cut: Some(100_000), silent: true, ..Reply::file(&all, 0) });
        let dir = temp("update-http");
        let dest = dir.join("a.exe");
        let stop = Stop::default();
        let began = std::time::Instant::now();
        let r = client(&s, &stop).download(&format!("{}/a.exe", s.url), &dest, 300_000, &sum(&file), &mut |at, _| {
            if at == 100_000 {
                stop.set()
            }
        });
        assert!(r.is_err());
        assert!(began.elapsed() < Duration::from_secs(5), "{:?}", began.elapsed());
        assert_eq!(std::fs::metadata(part_of(&dest)).unwrap().len(), 100_000);
        let _ = std::fs::remove_dir_all(dir);
    }
}
