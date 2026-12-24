//! Two ways past the services' Workers (tools/edge-worker/worker.mjs), used by `Net`.
//!
//! The copies. What everybody reads (the like counts, the community presets, the download counts,
//! the event's road) is put on our CDN every few minutes. A Worker on a free plan answers 100 000
//! requests a day for all copies of the app together; a file on the CDN has no such limit, so the
//! copy is read first and the service itself only when the copy is missing or has gone old. The pages of
//! the catalog's authors and their pictures are copied the same way, a file for each.
//!
//! The way round. Some providers cut connections to workers.dev. A call that could not connect
//! there goes to the same service through our own domain, and so do the calls after it for a while.

use std::collections::HashMap;

const ACCOUNT: &str = "https://d2pfx-api.hrdq.workers.dev/";
const UPLOAD: &str = "https://uploader.hrdq.workers.dev/";
const EVENT: &str = "https://d2pfx-event.u2777052587.workers.dev/";
const COUNTER: &str = "https://d2pfx-counter.hrdqfck.workers.dev/";
const CDN: &str = "https://cdn.dota2modmanager.com/live/";
const GATE: &str = "https://edge.dota2modmanager.com/";

const MINUTE_MS: f64 = 60_000.0;
/// How old a copy may be and still be shown without asking the service.
const LIST_AGE_MS: f64 = 180.0 * MINUTE_MS;
const ROAD_AGE_MS: f64 = 15.0 * MINUTE_MS;
/// The authors take turns, so a page is renewed less often than a list.
const PAGE_AGE_MS: f64 = 12.0 * 60.0 * MINUTE_MS;
/// How long a host that could not be reached is left alone.
const BLOCKED_MS: f64 = 30.0 * MINUTE_MS;

/// A public list: where the service answers it, where its copy is, how old that may be.
#[derive(Clone, Debug)]
pub struct Copy {
    pub url: String,
    pub copy: String,
    pub max_age_ms: f64,
}

pub struct Edge {
    pub copies: Vec<Copy>,
    /// the account service and the folder of the copies, for the people's pages
    pub people: (String, String),
    /// a service's address, and the same service through our domain
    pub gates: Vec<(String, String)>,
    blocked: HashMap<String, f64>,
}

impl Default for Edge {
    fn default() -> Edge {
        let copy = |url: String, name: &str, max_age_ms: f64| Copy { url, copy: format!("{CDN}{name}.bin"), max_age_ms };
        Edge {
            copies: vec![
                copy(format!("{ACCOUNT}api/counts"), "counts", LIST_AGE_MS),
                copy(format!("{ACCOUNT}api/presets"), "presets", LIST_AGE_MS),
                copy(format!("{ACCOUNT}api/authors"), "authors", LIST_AGE_MS),
                copy(format!("{ACCOUNT}api/badges/events"), "badge-events", LIST_AGE_MS),
                copy(format!("{COUNTER}downloads.json"), "downloads", LIST_AGE_MS),
                copy(format!("{EVENT}event/downloads"), "road", ROAD_AGE_MS),
            ],
            people: (ACCOUNT.into(), CDN.into()),
            gates: [(ACCOUNT, "account/"), (UPLOAD, "upload/"), (EVENT, "event/"), (COUNTER, "counter/")]
                .iter()
                .map(|(host, name)| (host.to_string(), format!("{GATE}{name}")))
                .collect(),
            blocked: HashMap::new(),
        }
    }
}

impl Edge {
    pub fn copy_of(&self, url: &str) -> Option<Copy> {
        self.copies.iter().find(|c| c.url == url).cloned().or_else(|| self.page_of(url))
    }

    /// Somebody's page by the author's name or by the handle, or the picture on it.
    fn page_of(&self, url: &str) -> Option<Copy> {
        let (service, cdn) = &self.people;
        let rest = url.strip_prefix(service.as_str())?.strip_prefix("api/people")?;
        let file = if let Some(query) = rest.strip_prefix('?') {
            let (_, name) = url::form_urlencoded::parse(query.as_bytes()).find(|(k, _)| k == "author")?;
            author_file(&name)
        } else {
            let who = rest.strip_prefix('/')?;
            let (handle, folder) = who.strip_suffix("/avatar").map_or((who, "people"), |h| (h, "avatar"));
            if !crate::social::is_handle(handle) {
                return None;
            }
            format!("{folder}/{handle}")
        };
        Some(Copy { url: url.to_string(), copy: format!("{cdn}{file}.bin"), max_age_ms: PAGE_AGE_MS })
    }

    /// The service a call is for, and the same call through our domain.
    pub fn gate_of(&self, url: &str) -> Option<(String, String)> {
        let (host, gate) = self.gates.iter().find(|(host, _)| url.starts_with(host.as_str()))?;
        Some((host.clone(), format!("{gate}{}", &url[host.len()..])))
    }

    pub fn is_blocked(&self, host: &str, now: f64) -> bool {
        self.blocked.get(host).is_some_and(|until| *until > now)
    }

    pub fn set_blocked(&mut self, host: &str, blocked: bool, now: f64) {
        if blocked {
            self.blocked.insert(host.to_string(), now + BLOCKED_MS);
        } else {
            self.blocked.remove(host);
        }
    }
}

/// Where an author's page lies: the name in hex, since a name may hold anything. The service takes
/// `Ann` and `ANN` for one author (ASCII letters only), and so does this; worker.mjs `authorFile`.
fn author_file(name: &str) -> String {
    let hex: String = name.trim().to_ascii_lowercase().bytes().map(|b| format!("{b:02x}")).collect();
    format!("author/{hex}")
}

/// How old a file is by the answer's own headers: the server's clock on both sides, so a computer
/// whose clock is wrong reads it the same.
pub fn age_ms(date: Option<&str>, last_modified: Option<&str>) -> Option<f64> {
    let at = |s: Option<&str>| Some(jiff::fmt::rfc2822::parse(s?.trim()).ok()?.timestamp().as_millisecond() as f64);
    Some((at(date)? - at(last_modified)?).max(0.0))
}

/// Whether an answer is our own domain's Worker failing, not the service speaking through it:
/// Cloudflare's own refusals, and the 502 it gives when the service cannot be reached.
pub fn gate_failed(status: u16, body: &[u8]) -> bool {
    let start = &body[..body.len().min(4096)];
    let has = |s: &[u8]| start.windows(s.len()).any(|w| w == s);
    (status == 429 && has(b"1027")) || status == 502 || status >= 520
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::net_fetch::{Direct, Net, NetError};

    /// A whole request: closing with some of it unread makes Windows reset the connection, and the
    /// client loses the answer.
    fn request(sock: &mut std::net::TcpStream) -> String {
        let (mut got, mut buf) = (Vec::new(), [0u8; 8192]);
        loop {
            let n = sock.read(&mut buf).unwrap_or(0);
            got.extend_from_slice(&buf[..n]);
            let text = String::from_utf8_lossy(&got).to_string();
            let body = text.to_ascii_lowercase().lines().find_map(|l| l.strip_prefix("content-length: ")?.parse().ok());
            if n == 0 || text.find("\r\n\r\n").is_some_and(|end| got.len() >= end + 4 + body.unwrap_or(0)) {
                return text;
            }
        }
    }

    /// A server on a local port that gives every request the same answer and keeps what it was asked.
    fn server(answer: String) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let keep = seen.clone();
        std::thread::spawn(move || {
            for sock in listener.incoming() {
                let Ok(mut sock) = sock else { break };
                let text = request(&mut sock);
                let head = text.lines().next().unwrap_or("").to_string();
                keep.lock().unwrap().push(head);
                let _ = sock.write_all(answer.as_bytes());
            }
        });
        (base, seen)
    }

    fn http(status: &str, headers: &str, body: &str) -> String {
        format!("HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
    }

    /// An address nothing listens on.
    fn dead() -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}/", l.local_addr().unwrap())
    }

    fn net(service: &str, copy: &str, gate: &str) -> Net {
        let net = Net::new(|| 1000.0);
        let mut e = net.edge();
        e.copies = vec![Copy { url: format!("{service}list"), copy: format!("{copy}list.bin"), max_age_ms: 600_000.0 }];
        e.gates = vec![(service.into(), format!("{gate}account/"))];
        drop(e);
        net
    }

    const NOW: &str = "Date: Thu, 24 Dec 2026 12:00:00 GMT\r\n";
    const RECENT: &str = "Last-Modified: Thu, 24 Dec 2026 11:55:00 GMT\r\n";
    const OLD: &str = "Last-Modified: Wed, 23 Dec 2026 11:55:00 GMT\r\n";

    fn list(net: &Net, service: &str, pressed: bool) -> Result<Direct, NetError> {
        let url = format!("{service}list");
        net.shared(&url, pressed, || net.direct_answer("GET", &url, &[], None, 3000))
    }

    #[test]
    fn a_recent_copy_is_read_and_the_service_is_not_asked() {
        let (service, asked) = server(http("200 OK", "", "live"));
        let (cdn, _) = server(http("200 OK", &format!("{NOW}{RECENT}"), "copy"));
        let net = net(&service, &cdn, &dead());
        assert_eq!(list(&net, &service, false).unwrap().body, b"copy");
        assert!(asked.lock().unwrap().is_empty(), "a read by everybody must not cost the service a request");
        assert_eq!(list(&net, &service, true).unwrap().body, b"live", "a refresh after a change asks the service");
    }

    #[test]
    fn a_service_that_is_down_leaves_the_copy_however_old() {
        let (service, _) = server(http("500 Internal Server Error", "", r#"{"error":"internal_error"}"#));
        let (cdn, _) = server(http("200 OK", &format!("{NOW}{OLD}"), "copy"));
        let net = net(&service, &cdn, &dead());
        for pressed in [false, true] {
            assert_eq!(list(&net, &service, pressed).unwrap().body, b"copy");
        }
        let (missing, _) = server(http("404 Not Found", "", "no"));
        net.edge().copies[0].copy = format!("{missing}list.bin");
        assert_eq!(list(&net, &service, false).unwrap().status, 500, "with no copy the service's answer stands");
    }

    #[test]
    fn a_host_this_network_blocks_is_asked_through_our_domain_and_not_again_for_a_while() {
        let service = dead();
        let (gate, asked) = server(http("200 OK", "", "round"));
        let net = net(&service, &dead(), &gate);
        let call = |m: &str| net.direct_answer(m, &format!("{service}api/likes?mod=a"), &[], Some(b"x"), 3000);
        assert_eq!(call("PUT").unwrap().body, b"round");
        assert!(net.edge().is_blocked(&service, 1000.0));
        assert_eq!(call("POST").unwrap().body, b"round");
        assert_eq!(asked.lock().unwrap()[0], "PUT /account/api/likes?mod=a HTTP/1.1");
        assert_eq!(asked.lock().unwrap().len(), 2);
    }

    #[test]
    fn an_upload_a_living_host_dropped_is_not_sent_a_second_time() {
        // the first connection is cut with no answer, the look at the host after it is answered
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let service = format!("http://{}/", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for (i, sock) in listener.incoming().enumerate() {
                let Ok(mut sock) = sock else { break };
                request(&mut sock);
                if i > 0 {
                    let _ = sock.write_all(http("404 Not Found", "", "no").as_bytes());
                }
            }
        });
        let (gate, asked) = server(http("200 OK", "", "round"));
        let net = net(&service, &dead(), &gate);
        assert!(net.direct_answer("POST", &format!("{service}api/submit"), &[], Some(b"mod"), 3000).is_err());
        assert!(asked.lock().unwrap().is_empty());
    }

    #[test]
    fn our_own_worker_over_its_limit_is_not_taken_for_the_services_answer() {
        assert!(gate_failed(429, b"error code: 1027"));
        assert!(!gate_failed(429, br#"{"error":"too_many_votes"}"#));
        assert!(!gate_failed(500, br#"{"error":"internal_error"}"#));
        let service = dead();
        let (gate, _) = server(http("429 Too Many Requests", "", "error code: 1027"));
        assert!(net(&service, &dead(), &gate).direct_answer("GET", &format!("{service}api/me"), &[], None, 3000).is_err());
    }

    #[test]
    fn the_shipped_addresses_lead_to_our_domain() {
        let e = Edge::default();
        assert_eq!(
            e.gate_of("https://uploader.hrdq.workers.dev/api/submit").unwrap().1,
            "https://edge.dota2modmanager.com/upload/api/submit"
        );
        assert!(e.gate_of("https://uploader.hrdq.workers.dev.evil.example/api/submit").is_none());
        let url = format!("{}/downloads.json", crate::download_stats::STATS_API);
        assert_eq!(e.copy_of(&url).unwrap().copy, "https://cdn.dota2modmanager.com/live/downloads.bin");
        assert!(e.copy_of(&format!("{}/event/downloads", crate::event_gift::EVENT_API)).is_some());
    }

    #[test]
    fn a_persons_page_and_picture_have_copies_and_the_signed_in_ones_do_not() {
        let e = Edge::default();
        let copy = |path: &str| e.copy_of(&format!("{ACCOUNT}{path}")).map(|c| c.copy.replace(CDN, ""));
        // the same names are in test/edge-worker.test.ts: both sides must come to one file
        assert_eq!(copy("api/people?author=Ann+B").unwrap(), "author/616e6e2062.bin");
        assert_eq!(copy("api/people?author=%D0%AF").unwrap(), "author/d0af.bin");
        assert_eq!(copy("api/people/abc0123xyz").unwrap(), "people/abc0123xyz.bin");
        assert_eq!(copy("api/people/abc0123xyz/avatar").unwrap(), "avatar/abc0123xyz.bin");
        for own in ["api/people/me", "api/people/../me", "api/people", "api/peoples?author=a", "api/me"] {
            assert_eq!(copy(own), None, "{own}");
        }
    }

    /// The real CDN, asked as the app asks it while the services do not answer:
    /// cargo test -p mm-core --lib the_real_copies -- --ignored --nocapture
    #[test]
    #[ignore = "asks the network"]
    fn the_real_copies_are_there_without_the_services() {
        let net = Net::default();
        let copies = net.edge().copies.clone();
        for c in copies {
            let down = || Err(NetError { message: "down".into(), offline: true, timeout: false, checksum: false });
            match net.shared(&c.url, false, down) {
                Ok(a) => {
                    let v: serde_json::Value = serde_json::from_slice(&a.body).unwrap();
                    let old = a.age_ms.unwrap_or(f64::NAN) / MINUTE_MS;
                    println!("{}: {} bytes, {old:.1} min old, {} keys", c.copy, a.body.len(), v.as_object().unwrap().len());
                }
                Err(e) => println!("{}: {}", c.copy, e.message),
            }
        }
    }
}
