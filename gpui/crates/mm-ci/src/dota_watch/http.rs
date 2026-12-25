//! Small HTTP seam for the Dota update tools. Network errors name `what` rather than the raw URL
//! so credentials such as the Discord webhook address can never leak into logs.

use std::io::Read;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

impl Response {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// ISO-8859-1 decode: GameTracking's text dumps can carry arbitrary non-UTF8 bytes.
    pub fn latin1(&self) -> String {
        self.body.iter().map(|&b| b as char).collect()
    }

    pub fn json(&self) -> Result<serde_json::Value, String> {
        serde_json::from_slice(&self.body).map_err(|e| format!("invalid JSON: {e}"))
    }
}

pub trait Http {
    fn request(
        &self,
        what: &str,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<Response, String>;
}

/// Real HTTP client backed by `ureq` with the system's TLS roots. Does not retry requests, matching
/// the former `fetchAt` helper so non-GET writes (GitHub issues, comments, Discord webhooks) are
/// never duplicated.
pub struct UreqHttp {
    agent: ureq::Agent,
}

impl UreqHttp {
    pub fn new() -> Self {
        let head = Some(Duration::from_secs(30));
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_resolve(head)
            .timeout_connect(head)
            .timeout_send_request(head)
            .timeout_recv_response(Some(Duration::from_secs(60)))
            // pak01_dir.txt is ~40 MB: bound silence per read rather than whole-body duration
            .timeout_per_read(Some(Duration::from_secs(60)))
            .tls_config(mm_core::net_fetch::tls())
            .build()
            .into();
        Self { agent }
    }
}

impl Default for UreqHttp {
    fn default() -> Self {
        Self::new()
    }
}

/// Format a `ureq::Error` without ever exposing `url` (e.g. a secret webhook address).
fn safe_ureq_error(err: &ureq::Error, what: &str, url: &str) -> String {
    let secret_url = !url.is_empty() && what != url;
    let reason = match err {
        ureq::Error::Io(e) => e.to_string(),
        ureq::Error::Timeout(t) => format!("timeout ({t:?})"),
        ureq::Error::HostNotFound => "host not found".into(),
        ureq::Error::ConnectionFailed => "connection failed".into(),
        ureq::Error::TooManyRedirects => "too many redirects".into(),
        ureq::Error::BadUri(_) => "bad URI".into(),
        ureq::Error::InvalidProxyUrl => "invalid proxy URL".into(),
        ureq::Error::RedirectFailed => "redirect failed".into(),
        ureq::Error::StatusCode(c) => format!("HTTP {c}"),
        ureq::Error::Tls(s) => format!("TLS error: {s}"),
        ureq::Error::Protocol(p) => format!("HTTP protocol error: {p}"),
        ureq::Error::Decompress(_, e) => format!("decompress error: {e}"),
        other if secret_url => {
            let text = other.to_string();
            if text.contains(url) {
                "request failed".into()
            } else {
                // also redact path/query components in case ureq formatted only part of the URL
                let path_part = url.split_once("://").and_then(|(_, rest)| rest.split_once('/')).map(|(_, p)| p);
                if path_part.is_some_and(|p| !p.is_empty() && text.contains(p)) {
                    "request failed".into()
                } else {
                    text
                }
            }
        }
        other => other.to_string(),
    };
    format!("{what}: {reason}")
}

impl Http for UreqHttp {
    fn request(
        &self,
        what: &str,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<Response, String> {
        let map_err = |e: ureq::Error| safe_ureq_error(&e, what, url);
        let res = match method {
            "GET" => {
                let mut req = self.agent.get(url);
                for (k, v) in headers {
                    req = req.header(*k, *v);
                }
                req.call().map_err(map_err)?
            }
            "POST" => {
                let mut req = self.agent.post(url);
                for (k, v) in headers {
                    req = req.header(*k, *v);
                }
                req.send(body.unwrap_or_default()).map_err(map_err)?
            }
            "PATCH" => {
                let mut req = self.agent.patch(url);
                for (k, v) in headers {
                    req = req.header(*k, *v);
                }
                req.send(body.unwrap_or_default()).map_err(map_err)?
            }
            other => return Err(format!("{what}: unsupported method {other}")),
        };
        let status = res.status().as_u16();
        // read through `into_reader()` so ~40 MB pak01_dir.txt is not clipped by ureq's 10 MB body cap
        let mut buf = Vec::new();
        res.into_body().into_reader().read_to_end(&mut buf).map_err(|e| format!("{what}: {e}"))?;
        Ok(Response { status, body: buf })
    }
}
