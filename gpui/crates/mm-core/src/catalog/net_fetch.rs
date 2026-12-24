//! A request across the mirror chain and a file brought to disk through it:
//! each mirror of a URL in turn, a failure noted against its host, the
//! first good answer taken; a download resumed from its `.part`, checked against the hash the
//! catalog published, and a mirror whose bytes do not match treated as a mirror that failed.
//!
//! The wait for an answer's headers is bounded; the body is cut only after a stretch of silence,
//! since a 300 MB mod on a slow line is not a stall.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Mutex, RwLock};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::catalog::edge::{age_ms, gate_failed, Edge};
use crate::net_mirrors::{host_of, Chain, Entry};

const ATTEMPTS_PER_MIRROR: usize = 2;

/// How long an answer may take to start, and how long its body may go silent.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    pub head_ms: u64,
    pub idle_ms: u64,
    /// a download that brings less than `slow_bytes` in this long goes on from another mirror
    pub slow_ms: u64,
    pub slow_bytes: u64,
}

impl Default for Timing {
    fn default() -> Self {
        Timing { head_ms: 10000, idle_ms: 30000, slow_ms: 15000, slow_bytes: 600_000 }
    }
}

/// Why a request came to nothing.
#[derive(Debug, Clone, PartialEq, thiserror::Error, serde::Serialize)]
#[error("{message}")]
pub struct NetError {
    pub message: String,
    /// no mirror could even be reached: the player's connection, not a server, is the story
    pub offline: bool,
    /// the answer or the body never came
    pub timeout: bool,
    /// every copy disagreed with the published hash
    pub checksum: bool,
}

impl NetError {
    fn new(message: impl Into<String>) -> NetError {
        NetError { message: message.into(), offline: false, timeout: false, checksum: false }
    }
}

/// An answer: its status and headers, and the body still to read.
pub struct Answer {
    pub status: u16,
    pub from: Entry,
    headers: Vec<(String, String)>,
    body: Box<dyn Read + Send>,
}

impl Answer {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    pub fn bytes(mut self) -> Result<Vec<u8>, NetError> {
        let mut buf = Vec::new();
        self.body.read_to_end(&mut buf).map_err(io_error)?;
        Ok(buf)
    }

    /// Reads the body up to `max` bytes, rejecting a larger response before or during the read.
    pub fn bytes_limited(mut self, max: usize) -> Result<Vec<u8>, NetError> {
        if self.header("content-length").and_then(|s| s.trim().parse::<u64>().ok()).is_some_and(|len| len > max as u64) {
            return Err(NetError::new(format!("response exceeds {max} bytes")));
        }
        let mut buf = Vec::new();
        self.body.by_ref().take((max as u64).saturating_add(1)).read_to_end(&mut buf).map_err(io_error)?;
        if buf.len() > max {
            return Err(NetError::new(format!("response exceeds {max} bytes")));
        }
        Ok(buf)
    }

    pub fn text(mut self) -> Result<String, NetError> {
        let mut buf = Vec::new();
        self.body.read_to_end(&mut buf).map_err(io_error)?;
        Ok(String::from_utf8_lossy(&buf).into_owned())
    }

    pub fn into_reader(self) -> Box<dyn Read + Send> {
        self.body
    }
}

/// A small call's whole answer (`Net::direct_answer`).
pub struct Direct {
    pub status: u16,
    pub kind: Option<String>,
    /// Retry-After, as the service wrote it
    pub retry_after: Option<String>,
    /// how long ago the file was written, when the answer says
    pub age_ms: Option<f64>,
    pub body: Vec<u8>,
}

/// Options for one walk along the mirrors.
#[derive(Default)]
pub struct FetchOptions<'a> {
    /// allow size-capped mirrors
    pub small: bool,
    /// the URL itself and nothing else
    pub trusted_only: bool,
    pub headers: Vec<(String, String)>,
    /// hosts already tried for this file and found wanting
    pub exclude: Vec<String>,
    pub log: Option<&'a mut dyn FnMut(&str)>,
}

/// The app's network: the chain, how each host is doing, and the user's proxy.
pub struct Net {
    chain: Mutex<Chain>,
    agent: RwLock<(Option<String>, ureq::Agent)>,
    timing: RwLock<Timing>,
    edge: Mutex<Edge>,
    now: fn() -> f64,
}

pub fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64)
}

/// The system's TLS and the system's trusted roots, as Electron's network stack uses them. ureq's
/// own default is a bundled root list, which native-tls takes as the only roots allowed: a host
/// whose chain ends in a root outside that list (the download counter on workers.dev) failed with
/// "unable to find any user-specified roots".
pub fn tls() -> ureq::tls::TlsConfig {
    ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build()
}

fn agent(proxy: Option<&str>, timing: Timing) -> ureq::Agent {
    let head = Some(Duration::from_millis(timing.head_ms));
    let tls = tls();
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_resolve(head)
        .timeout_connect(head)
        .timeout_send_request(head)
        .timeout_recv_response(head)
        // the body is watched for silence by `Watched`; this only ends a reader nobody waits on
        .timeout_recv_body(Some(Duration::from_secs(3600)))
        .tls_config(tls)
        .proxy(proxy.and_then(|p| ureq::Proxy::new(p).ok()))
        .build()
        .into()
}

fn io_error(e: std::io::Error) -> NetError {
    let timeout = e.kind() == std::io::ErrorKind::TimedOut;
    NetError { timeout, ..NetError::new(e.to_string()) }
}

/// A body read on its own thread, so that a read which never returns can be given up on.
struct Watched {
    rx: mpsc::Receiver<std::io::Result<Vec<u8>>>,
    idle: Duration,
    left: Vec<u8>,
    done: bool,
}

impl Watched {
    fn new(mut body: impl Read + Send + 'static, idle: Duration) -> Watched {
        let (tx, rx) = mpsc::sync_channel(4);
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                let r = body.read(&mut buf).map(|n| buf[..n].to_vec());
                let end = !matches!(&r, Ok(b) if !b.is_empty());
                if tx.send(r).is_err() || end {
                    break;
                }
            }
        });
        Watched { rx, idle, left: Vec::new(), done: false }
    }
}

impl Read for Watched {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if self.left.is_empty() && !self.done {
            match self.rx.recv_timeout(self.idle) {
                Ok(Ok(chunk)) if chunk.is_empty() => self.done = true,
                Ok(Ok(chunk)) => self.left = chunk,
                Ok(Err(e)) => return Err(e),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "the download timed out"))
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => self.done = true,
            }
        }
        let n = out.len().min(self.left.len());
        out[..n].copy_from_slice(&self.left[..n]);
        self.left.drain(..n);
        Ok(n)
    }
}

impl Default for Net {
    fn default() -> Self {
        Net::new(now_ms)
    }
}

/// How many times a download that broke off after making progress is picked up on its own.
const RESUME_TRIES: u32 = 8;
/// How long a host is given to answer at all, once a call to it has failed.
const PROBE_MS: u64 = 5000;
const COPY_MS: u64 = 8000;

impl Net {
    pub fn new(now: fn() -> f64) -> Net {
        Net {
            chain: Mutex::new(Chain::default()),
            agent: RwLock::new((None, agent(None, Timing::default()))),
            timing: RwLock::new(Timing::default()),
            edge: Mutex::new(Edge::default()),
            now,
        }
    }

    pub fn chain(&self) -> std::sync::MutexGuard<'_, Chain> {
        self.chain.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set_timing(&self, t: Option<Timing>) {
        let t = t.unwrap_or_default();
        *self.timing.write().unwrap_or_else(|e| e.into_inner()) = t;
        let proxy = self.agent.read().unwrap_or_else(|e| e.into_inner()).0.clone();
        *self.agent.write().unwrap_or_else(|e| e.into_inner()) = (proxy.clone(), agent(proxy.as_deref(), t));
    }

    /// The user's proxy, already validated; None goes direct.
    pub fn set_proxy(&self, proxy: Option<&str>) {
        let t = *self.timing.read().unwrap_or_else(|e| e.into_inner());
        let mut a = self.agent.write().unwrap_or_else(|e| e.into_inner());
        if a.0.as_deref() != proxy {
            *a = (proxy.map(String::from), agent(proxy, t));
        }
    }

    /// One request to exactly this URL, no mirrors, through the user's proxy, bounded as a whole
    /// by `timeout_ms`: the status and the body. For small calls to somebody else's service.
    pub fn direct(
        &self,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
        timeout_ms: u64,
    ) -> Result<(u16, Vec<u8>), NetError> {
        self.direct_typed(method, url, headers, body, timeout_ms).map(|(status, _, body)| (status, body))
    }

    /// `direct`, with the answer's Content-Type.
    pub fn direct_typed(
        &self,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
        timeout_ms: u64,
    ) -> Result<(u16, Option<String>, Vec<u8>), NetError> {
        self.direct_answer(method, url, headers, body, timeout_ms).map(|a| (a.status, a.kind, a.body))
    }

    pub fn edge(&self) -> std::sync::MutexGuard<'_, Edge> {
        self.edge.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `direct`, with all an answer says that a caller here reads. A service whose host this
    /// network does not let through is asked by way of our own domain (catalog/edge.rs).
    pub fn direct_answer(
        &self,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
        timeout_ms: u64,
    ) -> Result<Direct, NetError> {
        let gate = self.edge().gate_of(url);
        let Some((host, round)) = gate else { return self.ask(method, url, headers, body, timeout_ms) };
        let was_blocked = self.edge().is_blocked(&host, (self.now)());
        if !was_blocked {
            match self.ask(method, url, headers, body, timeout_ms) {
                Ok(a) => return Ok(a),
                // the host answers, so this call may have reached it: sent again, an upload would
                // be there twice
                Err(e) if self.ask("GET", &host, &[], None, PROBE_MS).is_ok() => return Err(e),
                Err(e) => match self.ask(method, &round, headers, body, timeout_ms) {
                    Ok(a) if !gate_failed(a.status, &a.body) => {
                        self.edge().set_blocked(&host, true, (self.now)());
                        return Ok(a);
                    }
                    _ => return Err(e),
                },
            }
        }
        match self.ask(method, &round, headers, body, timeout_ms) {
            Ok(a) if !gate_failed(a.status, &a.body) => Ok(a),
            _ => {
                self.edge().set_blocked(&host, false, (self.now)());
                self.ask(method, url, headers, body, timeout_ms)
            }
        }
    }

    /// The CDN's copy of a public list, and whether it is recent; None when there is no copy.
    fn copy(&self, url: &str) -> Option<(Direct, bool)> {
        let c = self.edge().copy_of(url)?;
        let a = self.ask("GET", &c.copy, &[], None, COPY_MS).ok().filter(|a| a.status == 200 && !a.body.is_empty())?;
        let recent = a.age_ms.is_some_and(|age| age <= c.max_age_ms);
        Some((a, recent))
    }

    /// What everybody may read: the CDN's copy while it is recent, else the service through `live`,
    /// else the copy however old. `now` asks the service first: a refresh button after a change.
    pub fn shared<E>(
        &self,
        url: &str,
        now: bool,
        live: impl FnOnce() -> Result<Direct, E>,
    ) -> Result<Direct, E> {
        let copy = if now { None } else { self.copy(url) };
        if let Some((a, true)) = copy {
            return Ok(a);
        }
        match live() {
            Ok(a) if (200..300).contains(&a.status) => Ok(a),
            other => copy.or_else(|| if now { self.copy(url) } else { None }).map_or(other, |(a, _)| Ok(a)),
        }
    }

    fn ask(
        &self,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
        timeout_ms: u64,
    ) -> Result<Direct, NetError> {
        let agent = self.agent.read().unwrap_or_else(|e| e.into_inner()).1.clone();
        let timeout = Some(Duration::from_millis(timeout_ms));
        let err = |e: ureq::Error| {
            let timeout = matches!(e, ureq::Error::Timeout(_));
            NetError { timeout, ..NetError::new(e.to_string()) }
        };
        // a method with a body, and one without; an unknown method is refused, never sent as GET
        macro_rules! with_headers {
            ($req:expr) => {{
                // the agent waits head_ms (10 s) for each step of a request, and the shorter bound
                // wins: the call's own one replaces those, or the upload API, which answers only
                // once it has opened the pull request, is cut off before it can
                let mut req = $req
                    .config()
                    .timeout_global(timeout)
                    .timeout_send_request(timeout)
                    .timeout_send_body(timeout)
                    .timeout_recv_response(timeout)
                    .build();
                for (k, v) in headers {
                    req = req.header(*k, *v);
                }
                req
            }};
        }
        let res = match method {
            "POST" => with_headers!(agent.post(url)).send(body.unwrap_or_default()).map_err(err)?,
            "PUT" => with_headers!(agent.put(url)).send(body.unwrap_or_default()).map_err(err)?,
            "DELETE" => with_headers!(agent.delete(url)).call().map_err(err)?,
            "GET" => with_headers!(agent.get(url)).call().map_err(err)?,
            other => return Err(NetError::new(format!("unsupported method {other}"))),
        };
        let status = res.status().as_u16();
        let header = |name: &str| res.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_string);
        let (kind, retry_after) = (header("content-type"), header("retry-after"));
        let age_ms = age_ms(header("date").as_deref(), header("last-modified").as_deref());
        let mut buf = Vec::new();
        res.into_body().into_reader().read_to_end(&mut buf).map_err(io_error)?;
        Ok(Direct { status, kind, retry_after, age_ms, body: buf })
    }

    fn get(&self, url: &str, headers: &[(String, String)]) -> Result<Answer, NetError> {
        let agent = self.agent.read().unwrap_or_else(|e| e.into_inner()).1.clone();
        let idle = Duration::from_millis(self.timing.read().unwrap_or_else(|e| e.into_inner()).idle_ms);
        let mut req = agent.get(url);
        for (k, v) in headers {
            req = req.header(k, v);
        }
        let res = req.call().map_err(|e| {
            let timeout = matches!(e, ureq::Error::Timeout(_));
            NetError { timeout, ..NetError::new(e.to_string()) }
        })?;
        let status = res.status().as_u16();
        let headers =
            res.headers().iter().map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("").to_string())).collect();
        let body = res.into_body().into_reader();
        Ok(Answer {
            status,
            from: Entry { url: url.into(), host: host_of(url), origin: false },
            headers,
            body: Box::new(Watched::new(body, idle)),
        })
    }

    /// One GET to exactly this URL without following redirects, through the user's proxy,
    /// with the body watched for silence. Callers validate each redirect target themselves.
    pub fn get_no_redirect(&self, url: &str) -> Result<Answer, NetError> {
        let agent = self.agent.read().unwrap_or_else(|e| e.into_inner()).1.clone();
        let idle = Duration::from_millis(self.timing.read().unwrap_or_else(|e| e.into_inner()).idle_ms);
        let res = agent
            .get(url)
            .config()
            .max_redirects(0)
            .max_redirects_will_error(false)
            .build()
            .call()
            .map_err(|e| {
                let timeout = matches!(e, ureq::Error::Timeout(_));
                NetError { timeout, ..NetError::new(e.to_string()) }
            })?;
        let status = res.status().as_u16();
        let headers =
            res.headers().iter().map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("").to_string())).collect();
        let body = res.into_body().into_reader();
        Ok(Answer {
            status,
            from: Entry { url: url.into(), host: host_of(url), origin: false },
            headers,
            body: Box::new(Watched::new(body, idle)),
        })
    }

    /// One request to exactly this URL, never the mirrors: the status and the named header of the
    /// answer, the body left unread. A 304 is an answer here, not a failure, and a mirror's
    /// validators are its own, not GitHub's, so the chain would only confuse the comparison.
    pub fn probe(
        &self,
        url: &str,
        headers: &[(String, String)],
        want: &str,
    ) -> Result<(u16, Option<String>), NetError> {
        let a = self.get(url, headers)?;
        Ok((a.status, a.header(want).map(str::to_string)))
    }

    /// The first mirror's answer that is not a failure. A 404 from the origin is the answer; from
    /// a mirror it only says that host has no copy yet, and the others are asked.
    pub fn fetch_mirrored(&self, url: &str, mut o: FetchOptions) -> Result<Answer, NetError> {
        let now = self.now;
        let candidates = {
            let chain = self.chain();
            let usable: Vec<Entry> = chain
                .entries_for(url, o.small, o.trusted_only)
                .into_iter()
                .filter(|e| !o.exclude.contains(&e.host))
                .collect();
            chain.live_order(usable, now())
        };
        let mut log = |m: &str| {
            if let Some(l) = o.log.as_mut() {
                l(m)
            }
        };
        let ranged = o.headers.iter().any(|(k, _)| k == "Range");
        let mut last: Option<NetError> = None;
        let mut missing: Option<Answer> = None;
        let mut lacking: Vec<String> = Vec::new();
        for _ in 0..ATTEMPTS_PER_MIRROR {
            for c in &candidates {
                if self.chain().stood_down(&c.host, now()) || lacking.contains(&c.host) {
                    continue;
                }
                let r = self.get(&c.url, &o.headers).and_then(|mut a| {
                    a.from = c.clone();
                    // 416: the part on disk is already as long as the file, which no other host changes
                    if a.ok() || a.status == 404 || (a.status == 416 && ranged) {
                        Ok(a)
                    } else {
                        Err(NetError::new(format!("HTTP {}", a.status)))
                    }
                });
                match r {
                    Ok(a) if a.status == 404 => {
                        if c.origin {
                            return Ok(a);
                        }
                        lacking.push(c.host.clone());
                        missing = Some(a);
                        log(&format!("mirror {} has no copy", c.host));
                    }
                    Ok(a) => {
                        self.chain().note_success(&c.host);
                        return Ok(a);
                    }
                    Err(e) => {
                        if e.timeout {
                            self.chain().note_stall(&c.host, &e.message, now());
                        } else {
                            self.chain().note_failure(&c.host, &e.message, now());
                        }
                        log(&format!("mirror {} failed: {}", c.host, e.message));
                        last = Some(e);
                    }
                }
            }
        }
        if let Some(a) = missing {
            return Ok(a);
        }
        let mut err = last.unwrap_or_else(|| NetError::new("no mirror answered"));
        err.offline = !regex_http(&err.message);
        Err(err)
    }

    /// Text from the first mirror that answers (catalog JSON, fingerprint map).
    pub fn fetch_text(&self, url: &str, mut o: FetchOptions) -> Result<String, NetError> {
        o.small = true;
        let a = self.fetch_mirrored(url, o)?;
        if !a.ok() {
            return Err(NetError::new(format!("HTTP {}", a.status)));
        }
        a.text()
    }

    /// Bring a file to disk, resuming where an interrupted attempt stopped. A mirror whose bytes
    /// miss `expect_sha256` loses its turn; when the hash came from a list somebody else keeps
    /// (`from_published_list`) and nothing matches, the origin's copy is the file.
    pub fn download_file(&self, url: &str, dest: &Path, d: DownloadOptions) -> Result<Download, NetError> {
        let DownloadOptions { on_progress, expect_sha256, from_published_list, log } = d;
        let (mut no_progress, mut no_log) = (|_: u64, _: u64| {}, |_: &str| {});
        let on_progress: &mut dyn FnMut(u64, u64) = match on_progress {
            Some(p) => p,
            None => &mut no_progress,
        };
        let log: &mut dyn FnMut(&str) = match log {
            Some(l) => l,
            None => &mut no_log,
        };
        let io = |e: std::io::Error| NetError::new(e.to_string());
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        let mut part = sibling(dest, ".part");
        let kept = sibling(dest, ".origin");
        let mut refused: Vec<String> = Vec::new();
        let mirror_count = self.chain().mirrors_for(url, false, false).len().max(1);
        let mut have_origin_copy = false;
        let mut attempt = 0;
        let mut picked_up = 0;
        // hosts that broke off or crawled in this download: the others go on from where they stopped
        let mut tired: Vec<String> = Vec::new();
        let mut every_host_had_a_turn = false;
        let timing = *self.timing.read().unwrap_or_else(|e| e.into_inner());
        loop {
            if !tired.is_empty() && tired.len() + refused.len() >= mirror_count {
                tired.clear();
                every_host_had_a_turn = true;
            }
            let mut have = std::fs::metadata(&part).map_or(0, |m| m.len());
            let headers = if have > 0 { vec![("Range".to_string(), format!("bytes={have}-"))] } else { vec![] };
            let exclude = refused.iter().chain(&tired).cloned().collect();
            let a = match self.fetch_mirrored(
                url,
                FetchOptions { headers, exclude, log: Some(&mut *log), ..Default::default() },
            ) {
                Ok(a) => a,
                // the hosts not tried yet are all down: back to the ones that did send something
                Err(_) if !tired.is_empty() => {
                    tired.clear();
                    every_host_had_a_turn = true;
                    continue;
                }
                Err(e) => return Err(e),
            };
            if a.status == 416 {
                log(&format!("{} has all of the file or more in its part, starting over", dest.display()));
                std::fs::remove_file(&part).map_err(io)?;
                continue;
            }
            if a.status == 404 && !tired.is_empty() {
                tired.push(a.from.host.clone());
                continue;
            }
            if !a.ok() {
                return Err(NetError::new(format!("HTTP {}", a.status)));
            }
            let host = a.from.host.clone();
            let resuming = a.status == 206 && have > 0;
            if !resuming && have > 0 && !tired.is_empty() && !every_host_had_a_turn {
                // no resume here, and what is on disk is worth more than this host
                log(&format!("resume refused by {host}, asking another"));
                tired.push(host);
                continue;
            }
            if !resuming && have > 0 {
                log(&format!("resume refused by {host}, starting over"));
                have = 0;
            }
            let total_header = a.header("content-length").and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(0);
            let total = if total_header > 0 { total_header + if resuming { have } else { 0 } } else { 0 };
            let origin = a.from.origin;
            {
                let open = |at: &Path, resuming: bool| {
                    std::fs::OpenOptions::new().create(true).write(true).append(resuming).truncate(!resuming).open(at)
                };
                // a .part another program holds (an antivirus reading it, a second copy of the app)
                // is waited for a moment, then left for a fresh one beside it (5.1.0's crash)
                let mut out = match while_held(|| open(&part, resuming)) {
                    Ok(f) => f,
                    // asked again from the start into the new one: a resumed body would not fit it
                    Err(e) if is_held(&e) && part != sibling(dest, ".2.part") => {
                        part = sibling(dest, ".2.part");
                        let _ = std::fs::remove_file(&part);
                        log(&format!("{} is held by another program, writing {} instead", dest.display(), part.display()));
                        continue;
                    }
                    Err(e) => return Err(io(e)),
                };
                let mut body = a.body;
                let mut loaded = have;
                let mut buf = vec![0u8; 64 * 1024];
                let others = !every_host_had_a_turn && mirror_count > refused.len() + tired.len() + 1;
                let mut window = (std::time::Instant::now(), loaded);
                let broke = loop {
                    let n = match body.read(&mut buf) {
                        Ok(n) => n,
                        Err(e) => break Some(io_error(e)),
                    };
                    if n == 0 {
                        break None;
                    }
                    loaded += n as u64;
                    on_progress(loaded, total);
                    out.write_all(&buf[..n]).map_err(io)?;
                    if others && window.0.elapsed().as_millis() as u64 >= timing.slow_ms {
                        let left = total.saturating_sub(loaded);
                        if loaded - window.1 < timing.slow_bytes && left > timing.slow_bytes {
                            break Some(NetError::new("too slow"));
                        }
                        window = (std::time::Instant::now(), loaded);
                    }
                };
                if let Some(e) = broke {
                    // A line that drops a few megabytes in left the person pressing Install again
                    // to resume it by hand (2026-11-16): a connection that was moving is picked
                    // up where it stopped, a few times, before the error goes to the window.
                    // Another mirror goes on with it when there is one: the bytes are the same.
                    if (loaded > have || others) && picked_up < RESUME_TRIES {
                        picked_up += 1;
                        tired.push(host.clone());
                        log(&format!("{host} broke off at {loaded} bytes ({}), picking it up", e.message));
                        continue;
                    }
                    return Err(e);
                }
            }
            let digest = sha256_file(&part).map_err(io)?;
            if expect_sha256.as_deref().is_some_and(|e| e != digest) {
                if from_published_list && origin {
                    let _ = std::fs::remove_file(&kept);
                    std::fs::rename(&part, &kept).map_err(io)?;
                    have_origin_copy = true;
                } else {
                    let _ = std::fs::remove_file(&part);
                }
                let name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.chain().note_failure(&host, "checksum mismatch", (self.now)());
                refused.push(host.clone());
                log(&format!("mirror {host} served {name} with the wrong checksum"));
                attempt += 1;
                if attempt < mirror_count {
                    continue;
                }
                if have_origin_copy {
                    let kind = sha256_file(&kept).map_err(io)?;
                    let _ = std::fs::remove_file(dest);
                    std::fs::rename(&kept, dest).map_err(io)?;
                    log(&format!("{name}: no copy matches the published hash; taking the one from the host the catalog names, which is where the list is built"));
                    let bytes = std::fs::metadata(dest).map_err(io)?.len();
                    return Ok(Download {
                        path: dest.to_path_buf(),
                        bytes,
                        sha256: kind,
                        resumed_from: 0,
                        unverified: true,
                    });
                }
                return Err(NetError { checksum: true, ..NetError::new(format!("checksum mismatch for {name}")) });
            }
            if have_origin_copy {
                let _ = std::fs::remove_file(&kept);
            }
            let _ = while_held(|| match std::fs::remove_file(dest) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                r => r,
            });
            while_held(|| std::fs::rename(&part, dest)).map_err(io)?;
            let bytes = std::fs::metadata(dest).map_err(io)?.len();
            return Ok(Download {
                path: dest.to_path_buf(),
                bytes,
                sha256: digest,
                resumed_from: if resuming { have } else { 0 },
                unverified: false,
            });
        }
    }
}

/// Whether an error is a server's answer ("HTTP 404 ..."), not a failure to reach it.
pub fn is_http_error(message: &str) -> bool {
    regex_http(message)
}

fn regex_http(message: &str) -> bool {
    let b = message.as_bytes();
    b.windows(6).any(|w| &w[..5] == b"HTTP " && w[5].is_ascii_digit())
}

fn sibling(dest: &Path, suffix: &str) -> PathBuf {
    let mut s = dest.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

pub fn sha256_file(p: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(p)?;
    let mut h = Sha256::new();
    let mut buf = vec![0; 1 << 16];
    loop {
        let n = std::io::Read::read(&mut f, &mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// How a download is watched and checked.
#[derive(Default)]
pub struct DownloadOptions<'a> {
    pub on_progress: Option<&'a mut dyn FnMut(u64, u64)>,
    pub expect_sha256: Option<String>,
    pub from_published_list: bool,
    pub log: Option<&'a mut dyn FnMut(&str)>,
}

/// A file on disk, and how it got there.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub path: PathBuf,
    pub bytes: u64,
    pub sha256: String,
    pub resumed_from: u64,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unverified: bool,
}

/// The proxy setting as the user typed it, checked without putting the address into an error:
/// `Ok(None)` is no proxy, `Ok(Some)` the address to use, `Err` the reason in Russian for `t`.
pub fn validate_download_proxy(value: &serde_json::Value) -> Result<Option<String>, String> {
    let Some(text) = value.as_str() else { return Err("Прокси должен быть адресом".into()) };
    let text = crate::js::trim(text);
    if text.is_empty() {
        return Ok(None);
    }
    let lower = text.to_ascii_lowercase();
    let rest = lower.strip_prefix("http://").or_else(|| lower.strip_prefix("https://"));
    if rest.is_none_or(|r| r.starts_with('/')) {
        return Err("Неверный адрес прокси".into());
    }
    let Ok(url) = url::Url::parse(text) else { return Err("Неверный адрес прокси".into()) };
    if url.scheme() != "http" && url.scheme() != "https" {
        return Err("Прокси должен использовать HTTP или HTTPS".into());
    }
    if url.host_str().is_none_or(str::is_empty)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some_and(|q| !q.is_empty())
        || url.fragment().is_some_and(|f| !f.is_empty())
        || url.path() != "/"
    {
        return Err("Укажи прокси в формате http://host:port".into());
    }
    if url.port() == Some(0) {
        return Err("Порт прокси должен быть от 1 до 65535".into());
    }
    Ok(Some(text.to_string()))
}

/// Settings' "test" button: one HEAD request through the proxy the user typed, ten seconds at
/// most. `{ ok: true }` or `{ error }`, the reason in Russian for the window's `t`.
pub fn test_download_proxy(value: &serde_json::Value) -> serde_json::Value {
    use serde_json::json;
    let proxy = match validate_download_proxy(value) {
        Err(e) => return json!({ "error": e }),
        Ok(None) => return json!({ "ok": true }),
        Ok(Some(p)) => p,
    };
    let Ok(p) = ureq::Proxy::new(&proxy) else {
        return json!({ "error": "Не удалось подключиться через прокси" });
    };
    let tls = tls();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(10)))
        .tls_config(tls)
        .proxy(Some(p))
        .build()
        .into();
    match agent.head("https://raw.githubusercontent.com/dota2modmanager/dota2-mod-manager/main/README.md").call() {
        Ok(r) if r.status().is_success() => json!({ "ok": true }),
        Ok(_) => json!({ "error": "Прокси не ответил успешно" }),
        Err(_) => json!({ "error": "Не удалось подключиться через прокси" }),
    }
}

/// Whether an error is a file another program holds open: Windows' sharing and lock violations,
/// a denied access (an antivirus scanning the file) and a busy file.
fn is_held(e: &std::io::Error) -> bool {
    matches!(e.raw_os_error(), Some(32) | Some(33))
        || matches!(e.kind(), std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ResourceBusy)
}

/// `f` again while the file it touches is held, five times over about a second.
fn while_held<T>(mut f: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let mut tries = 0;
    loop {
        match f() {
            Err(e) if is_held(&e) && tries < 4 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            r => return r,
        }
    }
}

#[cfg(test)]
mod tests {

    /// A download is checked against this; a file longer than one read is hashed whole.
    #[test]
    fn a_files_sha256_is_the_known_one_across_reads() {
        let p = std::env::temp_dir().join(format!("mm-sha-{}", uuid::Uuid::new_v4().simple()));
        std::fs::write(&p, b"abc").unwrap();
        assert_eq!(super::sha256_file(&p).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        std::fs::write(&p, vec![b'a'; 1_000_000]).unwrap();
        assert_eq!(super::sha256_file(&p).unwrap(), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
        let _ = std::fs::remove_file(p);
    }
    /// The line drops the first answer halfway; the download asks for the rest on its own.
    #[test]
    fn a_download_that_breaks_off_is_picked_up_where_it_stopped() {
        use std::io::{Read, Write};
        let file: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/mod.zip", listener.local_addr().unwrap());
        let served = file.clone();
        let server = std::thread::spawn(move || {
            let mut ranges = Vec::new();
            for _ in 0..2 {
                let (mut sock, _) = listener.accept().unwrap();
                let mut buf = [0u8; 8192];
                let n = sock.read(&mut buf).unwrap();
                let head = String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase();
                let from = head
                    .lines()
                    .find_map(|l| l.strip_prefix("range: bytes="))
                    .and_then(|r| r.trim_end_matches('-').parse::<usize>().ok());
                ranges.push(from);
                match from {
                    None => {
                        let h = format!(
                            "HTTP/1.1 200 OK
Content-Length: {}
Connection: close

",
                            served.len()
                        );
                        sock.write_all(h.as_bytes()).unwrap();
                        sock.write_all(&served[..120_000]).unwrap();
                    }
                    Some(at) => {
                        let rest = &served[at..];
                        let h = format!(
                            "HTTP/1.1 206 Partial Content
Content-Length: {}
Connection: close

",
                            rest.len()
                        );
                        sock.write_all(h.as_bytes()).unwrap();
                        sock.write_all(rest).unwrap();
                    }
                }
            }
            ranges
        });
        let dir = std::env::temp_dir().join(format!("mm-resume-{}", uuid::Uuid::new_v4().simple()));
        let dest = dir.join("mod.zip");
        let got = super::Net::new(|| 0.0).download_file(&url, &dest, Default::default());
        let bytes = std::fs::read(&dest).ok();
        let _ = std::fs::remove_dir_all(&dir);
        // checked before the server is waited on: a download that gave up never sends it the second request
        got.unwrap();
        let ranges = server.join().unwrap();
        assert_eq!(ranges, vec![None, Some(120_000)]);
        assert_eq!(bytes.as_deref(), Some(&file[..]));
    }

    /// How a test's mirror treats the file: sends all that is asked, breaks off after so many bytes,
    /// or sends that many and then crawls.
    #[derive(Clone, Copy)]
    enum Host {
        Good,
        Breaks(usize),
        Crawls(usize),
    }

    /// Which mirror was asked, and the byte it was asked to start from.
    type Asked = std::sync::Arc<std::sync::Mutex<Vec<(usize, usize)>>>;

    /// The file on several mirrors, each on a port of its own; what each was asked to start from.
    fn mirrors(file: &[u8], hosts: &[Host]) -> (super::Net, Asked) {
        use std::io::{Read, Write};
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut list = Vec::new();
        for (i, how) in hosts.iter().copied().enumerate() {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let base = format!("http://{}/", listener.local_addr().unwrap());
            list.push(crate::net_mirrors::Mirror {
                host: format!("mirror-{i}"),
                map: crate::net_mirrors::Map::Prefix(base),
                origin: i == 0,
                small_only: false,
                pictures: None,
            });
            let (file, asked) = (file.to_vec(), asked.clone());
            std::thread::spawn(move || {
                for sock in listener.incoming() {
                    let Ok(mut sock) = sock else { break };
                    let mut buf = [0u8; 8192];
                    let n = sock.read(&mut buf).unwrap_or(0);
                    let head = String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase();
                    let from = head
                        .lines()
                        .find_map(|l| l.strip_prefix("range: bytes="))
                        .and_then(|r| r.trim_end_matches('-').parse::<usize>().ok())
                        .unwrap_or(0);
                    asked.lock().unwrap().push((i, from));
                    if from >= file.len() {
                        let _ = sock.write_all(b"HTTP/1.1 416 Range\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                        continue;
                    }
                    let rest = &file[from..];
                    let status = if from > 0 { "206 Partial Content" } else { "200 OK" };
                    let h = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", rest.len());
                    let _ = sock.write_all(h.as_bytes());
                    match how {
                        Host::Good => drop(sock.write_all(rest)),
                        Host::Breaks(n) => drop(sock.write_all(&rest[..n.min(rest.len())])),
                        Host::Crawls(n) => {
                            let _ = sock.write_all(&rest[..n.min(rest.len())]);
                            for b in rest[n.min(rest.len())..].chunks(100) {
                                std::thread::sleep(std::time::Duration::from_millis(20));
                                if sock.write_all(b).is_err() {
                                    break;
                                }
                            }
                        }
                    }
                }
            });
        }
        let net = super::Net::new(|| 0.0);
        net.set_timing(Some(super::Timing { slow_ms: 200, slow_bytes: 50_000, ..Default::default() }));
        net.chain().set_mirrors(Some(list));
        (net, asked)
    }

    fn fetched(net: &super::Net, file: &[u8], part: Option<&[u8]>) {
        let dir = std::env::temp_dir().join(format!("mm-mirrors-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("mod.zip");
        if let Some(p) = part {
            std::fs::write(dir.join("mod.zip.part"), p).unwrap();
        }
        let url = format!("{}h6rd/x/main/mod.zip", crate::net_mirrors::RAW_HOST);
        let got = net.download_file(&url, &dest, Default::default());
        let bytes = std::fs::read(&dest).ok();
        let _ = std::fs::remove_dir_all(&dir);
        got.unwrap();
        assert!(bytes.as_deref() == Some(file), "the file came whole");
    }

    /// Providers that cut a connection a few megabytes in cut it again at the same host: the next
    /// mirror goes on from the same byte.
    #[test]
    fn a_host_that_breaks_off_or_crawls_hands_the_download_to_the_next_mirror() {
        let file: Vec<u8> = (0..400_000u32).map(|i| (i % 251) as u8).collect();
        let (net, asked) = mirrors(&file, &[Host::Breaks(120_000), Host::Crawls(64_000), Host::Good]);
        fetched(&net, &file, None);
        let asked = asked.lock().unwrap().clone();
        assert_eq!(asked.iter().map(|a| a.0).collect::<Vec<_>>(), [0, 1, 2]);
        assert_eq!(asked[1].1, 120_000);
        assert!(asked[2].1 > 120_000, "{asked:?}");
    }

    #[test]
    fn when_every_host_breaks_off_they_are_asked_again_in_turn() {
        let file: Vec<u8> = (0..400_000u32).map(|i| (i % 251) as u8).collect();
        let (net, _) = mirrors(&file, &[Host::Breaks(100_000), Host::Breaks(100_000)]);
        fetched(&net, &file, None);
    }

    /// A download that finished and could not be renamed left a whole `.part`, and every later try
    /// asked for the bytes after its end: "HTTP 416" for good.
    #[test]
    fn a_part_as_long_as_the_file_is_fetched_anew() {
        let file: Vec<u8> = (0..100_000u32).map(|i| (i % 251) as u8).collect();
        let (net, asked) = mirrors(&file, &[Host::Good, Host::Good]);
        fetched(&net, &file, Some(&file));
        assert_eq!(*asked.lock().unwrap(), [(0, 100_000), (0, 0)]);
    }

    /// The server answers 304 to a request that holds its validator, and 200 with the validator otherwise.
    #[test]
    fn a_probe_reports_the_status_and_the_header_and_takes_304_as_an_answer() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/mods.json", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut sock, _) = listener.accept().unwrap();
                let mut buf = [0u8; 8192];
                let n = sock.read(&mut buf).unwrap();
                let head = String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase();
                let reply = if head.contains("if-none-match: \"v1\"") {
                    "HTTP/1.1 304 Not Modified\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n"
                } else {
                    "HTTP/1.1 200 OK\r\nETag: \"v1\"\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}"
                };
                sock.write_all(reply.as_bytes()).unwrap();
            }
        });
        let net = super::Net::new(|| 0.0);
        let plain = net.probe(&url, &[], "etag").unwrap();
        let held = net.probe(&url, &[("If-None-Match".into(), "\"v1\"".into())], "etag").unwrap();
        server.join().unwrap();
        assert_eq!(plain, (200, Some("\"v1\"".to_string())));
        assert_eq!(held.0, 304);
    }

    /// The catalog's upload API answers a mod with styles only after it has opened the pull request,
    /// well past the agent's wait for a head; a call given its own bound waits that long.
    #[test]
    fn a_direct_call_waits_its_own_bound_for_the_answer_not_the_agents() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/api/submit", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut buf = [0u8; 8192];
            let _ = sock.read(&mut buf).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(600));
            let reply = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}";
            sock.write_all(reply.as_bytes()).unwrap();
        });
        let net = super::Net::new(|| 0.0);
        net.set_timing(Some(super::Timing { head_ms: 200, ..Default::default() }));
        let got = net.direct("POST", &url, &[], Some(b"form"), 5000);
        server.join().unwrap();
        assert_eq!(got.unwrap(), (200, b"{}".to_vec()));
    }

    #[test]
    fn requests_trust_the_systems_roots_not_a_bundled_list() {
        // a bundled list failed every request to the download counter on workers.dev
        assert!(matches!(super::tls().root_certs(), ureq::tls::RootCerts::PlatformVerifier));
    }

    /// 5.1.0 crashed on a .part an antivirus held: such a file is waited for, anything else is not.
    #[test]
    fn a_held_file_is_waited_for_a_moment() {
        let held = || std::io::Error::from_raw_os_error(32);
        assert!(super::is_held(&held()));
        assert!(!super::is_held(&std::io::Error::from(std::io::ErrorKind::NotFound)));
        let mut calls = 0;
        let r = super::while_held(|| {
            calls += 1;
            if calls < 3 { Err(held()) } else { Ok(calls) }
        });
        assert_eq!(r.unwrap(), 3);
        let mut calls = 0;
        let r: std::io::Result<()> = super::while_held(|| {
            calls += 1;
            Err(held())
        });
        assert!(r.is_err());
        assert_eq!(calls, 5);
    }

    /// A mod whose bytes are not the ones the catalog published does not reach the disk.
    #[test]
    fn a_file_with_another_hash_than_the_published_one_is_refused_and_leaves_nothing() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/mod.zip", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for sock in listener.incoming() {
                let mut sock = sock.unwrap();
                let mut buf = [0u8; 8192];
                let _ = sock.read(&mut buf);
                let _ = sock.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\nabc");
            }
        });
        let dir = std::env::temp_dir().join(format!("mm-hash-{}", uuid::Uuid::new_v4().simple()));
        let dest = dir.join("mod.zip");
        let net = super::Net::new(|| 0.0);
        let ask = |sha: &str| super::DownloadOptions {
            expect_sha256: Some(sha.into()),
            from_published_list: true,
            ..Default::default()
        };
        let err = net.download_file(&url, &dest, ask(&"0".repeat(64))).unwrap_err();
        assert!(err.checksum, "{err:?}");
        assert_eq!(std::fs::read_dir(&dir).map_or(0, |d| d.count()), 0, "the refused bytes stayed on the disk");
        let right = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(net.download_file(&url, &dest, ask(right)).unwrap().bytes, 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_proxy_is_an_address_and_a_port_and_a_refusal_does_not_repeat_it() {
        use serde_json::json;
        let ask = |v: &str| super::validate_download_proxy(&json!(v));
        assert_eq!(ask("  "), Ok(None));
        assert_eq!(ask(" http://127.0.0.1:8080 "), Ok(Some("http://127.0.0.1:8080".into())));
        assert_eq!(ask("https://proxy.example"), Ok(Some("https://proxy.example".into())));
        for bad in [
            "proxy.example:8080", "ftp://proxy.example:21", "socks5://proxy.example:1080", "http:///x", "file:///C:/x",
            "http://user:secret@proxy.example:8080", "http://proxy.example/path", "http://proxy.example/?a=1", "http://proxy.example:0",
        ] {
            let why = ask(bad).expect_err(bad);
            assert!(!why.contains("proxy.example") && !why.contains("secret"), "{why}");
        }
        assert!(super::validate_download_proxy(&json!(7)).is_err());
    }

    #[test]
    fn bytes_limited_rejects_oversized_header_and_body() {
        let answer = |headers: Vec<(&str, &str)>, data: Vec<u8>| super::Answer {
            status: 200,
            from: super::Entry { host: "test".into(), url: "https://test/a.mp4".into(), origin: false },
            headers: headers.into_iter().map(|(k, v)| (k.into(), v.into())).collect(),
            body: Box::new(std::io::Cursor::new(data)),
        };
        assert_eq!(answer(vec![("Content-Length", "4")], vec![1, 2, 3, 4]).bytes_limited(4).unwrap(), vec![1, 2, 3, 4]);
        assert!(answer(vec![("Content-Length", "10")], vec![1, 2]).bytes_limited(4).is_err());
        assert!(answer(vec![], vec![1, 2, 3, 4, 5]).bytes_limited(4).is_err());
    }
}
