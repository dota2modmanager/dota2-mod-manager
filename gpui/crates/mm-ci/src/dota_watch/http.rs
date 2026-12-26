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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HttpError {
    /// The remote host gave no answer (DNS failure, refused/reset socket, timeout, I/O error).
    Unreachable(String),
    /// Any other failure (bad URI, TLS handshake error, protocol error, unsupported method).
    Other(String),
}

impl HttpError {
    pub fn into_message(self) -> String {
        match self {
            Self::Unreachable(m) | Self::Other(m) => m,
        }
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

    /// Like `request`, keeping an unanswered network failure apart from any other error as a value.
    fn request_classified(
        &self,
        what: &str,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<Response, HttpError> {
        self.request(what, method, url, headers, body).map_err(HttpError::Other)
    }

    /// HEAD request returning `(status, content_length)`.
    fn head_content_length(&self, what: &str, url: &str) -> Result<(u16, Option<u64>), String> {
        self.head_with(what, url, &[])
    }

    fn head_with(&self, what: &str, url: &str, headers: &[(&str, &str)]) -> Result<(u16, Option<u64>), String> {
        let res = self.request(what, "HEAD", url, headers, None)?;
        Ok((res.status, None))
    }

    /// HEAD request returning `(status, header_value)` for a single response header.
    fn head_header(&self, what: &str, url: &str, header: &str) -> Result<(u16, Option<String>), String> {
        let _ = header;
        let res = self.request(what, "HEAD", url, &[], None)?;
        Ok((res.status, None))
    }

    /// POST of a body that is `parts` end to end, so that a large file needs no second copy.
    fn post_parts(&self, what: &str, url: &str, headers: &[(&str, &str)], parts: &[&[u8]]) -> Result<Response, String> {
        self.request(what, "POST", url, headers, Some(&parts.concat()))
    }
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

impl UreqHttp {
    /// For the release tools, whose files are hundreds of megabytes: a server gets the five
    /// minutes `fetch` gave it to answer, after an upload above all.
    pub fn for_release() -> Self {
        let head = Some(Duration::from_secs(30));
        let slow = Some(Duration::from_secs(300));
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_resolve(head)
            .timeout_connect(head)
            .timeout_send_request(head)
            .timeout_recv_response(slow)
            .timeout_per_read(slow)
            .tls_config(mm_core::net_fetch::tls())
            .build()
            .into();
        Self { agent }
    }

    /// Client bounded by a single total timeout per request (matching `AbortSignal.timeout`).
    pub fn with_timeout(timeout: Duration) -> Self {
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(timeout))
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

fn classify_ureq_error(err: &ureq::Error, what: &str, url: &str) -> HttpError {
    let msg = safe_ureq_error(err, what, url);
    match err {
        ureq::Error::HostNotFound
        | ureq::Error::ConnectionFailed
        | ureq::Error::Timeout(_)
        | ureq::Error::Io(_) => HttpError::Unreachable(msg),
        _ => HttpError::Other(msg),
    }
}

/// Skip `Host` and `Content-Length` when forwarding headers to `ureq`: `ureq` always emits them
/// itself from the URL and the body slice, so passing them again would send duplicate headers and
/// break SigV4 verification.
fn skip_auto_header(name: &str) -> bool {
    name.eq_ignore_ascii_case("host") || name.eq_ignore_ascii_case("content-length")
}

/// The address as it goes on the wire. `ureq` refuses one with a space in it, and names in the
/// catalog have them, so such an address is encoded the way `fetch` does. One that is fine already
/// (a signed one above all) is left as it is.
fn wire_url(url: &str) -> String {
    if url.parse::<ureq::http::Uri>().is_ok() {
        return url.to_string();
    }
    url::Url::parse(url).map_or_else(|_| url.to_string(), String::from)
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
        self.request_classified(what, method, url, headers, body)
            .map_err(HttpError::into_message)
    }

    fn request_classified(
        &self,
        what: &str,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<Response, HttpError> {
        let map_err = |e: ureq::Error| classify_ureq_error(&e, what, url);
        let wire = wire_url(url);
        let wire = wire.as_str();
        let res = match method {
            "GET" => {
                let mut req = self.agent.get(wire);
                for (k, v) in headers {
                    if !skip_auto_header(k) {
                        req = req.header(*k, *v);
                    }
                }
                req.call().map_err(map_err)?
            }
            "HEAD" => {
                let mut req = self.agent.head(wire);
                for (k, v) in headers {
                    if !skip_auto_header(k) {
                        req = req.header(*k, *v);
                    }
                }
                req.call().map_err(map_err)?
            }
            "DELETE" => {
                let mut req = self.agent.delete(wire);
                for (k, v) in headers {
                    if !skip_auto_header(k) {
                        req = req.header(*k, *v);
                    }
                }
                req.call().map_err(map_err)?
            }
            "POST" => {
                let mut req = self.agent.post(wire);
                for (k, v) in headers {
                    if !skip_auto_header(k) {
                        req = req.header(*k, *v);
                    }
                }
                req.send(body.unwrap_or_default()).map_err(map_err)?
            }
            "PUT" => {
                let mut req = self.agent.put(wire);
                for (k, v) in headers {
                    if !skip_auto_header(k) {
                        req = req.header(*k, *v);
                    }
                }
                req.send(body.unwrap_or_default()).map_err(map_err)?
            }
            "PATCH" => {
                let mut req = self.agent.patch(wire);
                for (k, v) in headers {
                    if !skip_auto_header(k) {
                        req = req.header(*k, *v);
                    }
                }
                req.send(body.unwrap_or_default()).map_err(map_err)?
            }
            other => return Err(HttpError::Other(format!("{what}: unsupported method {other}"))),
        };
        let status = res.status().as_u16();
        if method == "HEAD" {
            return Ok(Response { status, body: Vec::new() });
        }
        // read through `into_reader()` so ~40 MB pak01_dir.txt is not clipped by ureq's 10 MB body cap
        // sized from the answer, so that a large download is not copied as the buffer grows
        let announced = res.body().content_length().unwrap_or(0).min(1 << 30);
        let mut buf = Vec::with_capacity(announced as usize);
        res.into_body()
            .into_reader()
            .read_to_end(&mut buf)
            .map_err(|e| HttpError::Unreachable(format!("{what}: {e}")))?;
        Ok(Response { status, body: buf })
    }

    fn head_with(&self, what: &str, url: &str, headers: &[(&str, &str)]) -> Result<(u16, Option<u64>), String> {
        let mut req = self.agent.head(wire_url(url));
        for (k, v) in headers {
            if !skip_auto_header(k) {
                req = req.header(*k, *v);
            }
        }
        let res = req.call().map_err(|e| safe_ureq_error(&e, what, url))?;
        let status = res.status().as_u16();
        let len = res
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<u64>().ok());
        Ok((status, len))
    }

    fn head_header(&self, what: &str, url: &str, header: &str) -> Result<(u16, Option<String>), String> {
        let res = self
            .agent
            .head(wire_url(url))
            .call()
            .map_err(|e| safe_ureq_error(&e, what, url))?;
        let status = res.status().as_u16();
        let val = res
            .headers()
            .get(header)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        Ok((status, val))
    }

    fn post_parts(&self, what: &str, url: &str, headers: &[(&str, &str)], parts: &[&[u8]]) -> Result<Response, String> {
        let mut req = self.agent.post(wire_url(url));
        for (k, v) in headers {
            if !skip_auto_header(k) {
                req = req.header(*k, *v);
            }
        }
        let length: usize = parts.iter().map(|p| p.len()).sum();
        let mut body = Chain(parts.to_vec());
        let res = req
            .header("Content-Length", length.to_string())
            .send(ureq::SendBody::from_reader(&mut body))
            .map_err(|e| safe_ureq_error(&e, what, url))?;
        let status = res.status().as_u16();
        let mut buf = Vec::new();
        res.into_body().into_reader().read_to_end(&mut buf).map_err(|e| format!("{what}: {e}"))?;
        Ok(Response { status, body: buf })
    }
}

/// Slices read one after another.
struct Chain<'a>(Vec<&'a [u8]>);

impl Read for Chain<'_> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        while let Some(first) = self.0.first_mut() {
            if !first.is_empty() {
                return first.read(out);
            }
            self.0.remove(0);
        }
        Ok(0)
    }
}

#[cfg(test)]
mod wire_tests {
    use super::wire_url;

    #[test]
    fn an_address_with_spaces_is_encoded_and_an_encoded_one_is_left_alone() {
        assert_eq!(
            wire_url("https://raw.example/previews/Black & White Маска.webp"),
            "https://raw.example/previews/Black%20&%20White%20%D0%9C%D0%B0%D1%81%D0%BA%D0%B0.webp"
        );
        let signed = "https://a.example/b/Blast%20Off%21.zip?list-type=2&prefix=a%2Fb";
        assert_eq!(wire_url(signed), signed);
    }
}
