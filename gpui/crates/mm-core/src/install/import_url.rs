//! Downloading a mod from a direct https link into a staged temp folder so the regular
//! importer (`import_paths`) can take it in like a dropped file.

use std::fs::File;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::PathBuf;

use url::{Host, Url};

use crate::i18n::t;
use crate::import::{mkdtemp, Staged};
use crate::net_fetch::Net;

/// 2 GiB cap on a direct link download.
pub const MAX_DOWNLOAD_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_REDIRECTS: usize = 10;
const MOD_EXTS: [&str; 4] = [".vpk", ".zip", ".7z", ".rar"];

fn is_blocked_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || o[0] == 0
        || (o[0] == 100 && (o[1] & 0xc0) == 64)
}

fn is_blocked_v6(ip: Ipv6Addr) -> bool {
    let s = ip.segments();
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (s[0] & 0xfe00) == 0xfc00
        || (s[0] & 0xffc0) == 0xfe80
        || ip.to_ipv4_mapped().is_some_and(is_blocked_v4)
        || (s[0..6] == [0, 0, 0, 0, 0, 0]
            && is_blocked_v4(Ipv4Addr::new((s[6] >> 8) as u8, s[6] as u8, (s[7] >> 8) as u8, s[7] as u8)))
}

/// Check a URL before connecting to it (and again after every redirect).
/// `allow_private` lets tests point at a local fake HTTP server without a global toggle.
pub fn validate_url(raw: &str, allow_private: bool) -> Result<Url, String> {
    let trimmed = raw.trim();
    let u = Url::parse(trimmed).map_err(|_| t("Нужна прямая https-ссылка", &[]))?;
    let scheme_ok = if allow_private { matches!(u.scheme(), "https" | "http") } else { u.scheme() == "https" };
    if !scheme_ok {
        return Err(t("Нужна прямая https-ссылка", &[]));
    }
    if !u.username().is_empty() || u.password().is_some() {
        return Err(t("В ссылке не должно быть логина и пароля", &[]));
    }
    let Some(host) = u.host() else {
        return Err(t("Нужна прямая https-ссылка", &[]));
    };
    if !allow_private {
        match host {
            Host::Ipv4(v4) if is_blocked_v4(v4) => return Err(t("Локальные адреса не принимаются", &[])),
            Host::Ipv6(v6) if is_blocked_v6(v6) => return Err(t("Локальные адреса не принимаются", &[])),
            Host::Domain(domain) => {
                let h = domain.trim_end_matches('.').to_ascii_lowercase();
                if h.is_empty() || h == "localhost" || h.ends_with(".localhost") || h == "local" || h.ends_with(".local")
                {
                    return Err(t("Локальные адреса не принимаются", &[]));
                }
                if let Ok(ip) = h.parse::<IpAddr>() {
                    let blocked = match ip {
                        IpAddr::V4(v4) => is_blocked_v4(v4),
                        IpAddr::V6(v6) => is_blocked_v6(v6),
                    };
                    if blocked {
                        return Err(t("Локальные адреса не принимаются", &[]));
                    }
                }
            }
            _ => {}
        }
    }
    Ok(u)
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(hi), Some(lo)) = (hex_val(b[i + 1]), hex_val(b[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Split a Content-Disposition header on `;`, keeping quoted strings intact.
fn split_params(header: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut in_quotes = false;
    let mut escaped = false;
    for (i, c) in header.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match c {
            '\\' if in_quotes => escaped = true,
            '"' => in_quotes = !in_quotes,
            ';' if !in_quotes => {
                parts.push(&header[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&header[start..]);
    parts
}

fn unquote(val: &str) -> String {
    let v = val.trim();
    if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
        let mut out = String::with_capacity(v.len() - 2);
        let mut escaped = false;
        for c in v[1..v.len() - 1].chars() {
            if escaped {
                out.push(c);
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else {
                out.push(c);
            }
        }
        out
    } else {
        v.to_string()
    }
}

/// Extract a file name from Content-Disposition (`filename*` wins over `filename`).
pub fn filename_from_disposition(header: &str) -> Option<String> {
    let mut ext_name: Option<String> = None;
    let mut plain_name: Option<String> = None;
    for part in split_params(header).into_iter().skip(1) {
        let Some((k, v)) = part.split_once('=') else { continue };
        let key = k.trim();
        if key.eq_ignore_ascii_case("filename*") {
            let v = v.trim().trim_matches('"');
            if let Some((_, rest)) = v.split_once('\'') {
                if let Some((_, encoded)) = rest.split_once('\'') {
                    let decoded = percent_decode(encoded);
                    if !decoded.is_empty() {
                        ext_name = Some(decoded);
                    }
                }
            }
        } else if key.eq_ignore_ascii_case("filename") {
            let decoded = percent_decode(&unquote(v));
            if !decoded.is_empty() {
                plain_name = Some(decoded);
            }
        }
    }
    ext_name.or(plain_name)
}

fn filename_from_url(url: &Url) -> Option<String> {
    url.path_segments()?.rev().find(|s| !s.is_empty()).map(percent_decode)
}

fn sanitize_file_name(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or("");
    let cleaned: String = base
        .chars()
        .filter(|&c| !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') && !c.is_control())
        .collect();
    cleaned.trim().trim_end_matches('.').to_string()
}

fn truncate_chars(s: &str, max: usize) -> &str {
    match s.char_indices().nth(max) {
        Some((i, _)) => &s[..i],
        None => s,
    }
}

/// Sniff a mod's container extension from the first bytes of the file.
pub fn sniff_extension(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(b"PK\x03\x04") {
        Some(".zip")
    } else if head.starts_with(b"7z\xBC\xAF\x27\x1C") {
        Some(".7z")
    } else if head.starts_with(b"Rar!") {
        Some(".rar")
    } else if head.starts_with(&[0x34, 0x12, 0xAA, 0x55]) {
        Some(".vpk")
    } else {
        None
    }
}

/// Pick the staged file name from Content-Disposition or the URL path, falling back to magic bytes.
pub fn resolve_file_name(disposition: Option<&str>, url: &Url, head: &[u8]) -> Result<String, String> {
    let raw = disposition.and_then(filename_from_disposition).or_else(|| filename_from_url(url));
    let clean = raw.as_deref().map(sanitize_file_name).unwrap_or_default();
    let lower = clean.to_ascii_lowercase();
    if let Some(ext) = MOD_EXTS.iter().find(|&&e| lower.ends_with(e)) {
        let stem = clean[..clean.len() - ext.len()].trim().trim_matches('.');
        let stem = truncate_chars(if stem.is_empty() { "mod" } else { stem }, 120);
        let actual_ext = &clean[clean.len() - ext.len()..];
        return Ok(format!("{stem}{actual_ext}"));
    }
    let Some(ext) = sniff_extension(head) else {
        return Err(t("По ссылке не мод: нужен .vpk, .zip, .7z или .rar", &[]));
    };
    let stem = clean.trim().trim_matches('.');
    let stem = truncate_chars(if stem.is_empty() { "mod" } else { stem }, 120);
    Ok(format!("{stem}{ext}"))
}

/// Download `raw_url` into a fresh `mm-link-*` temp folder, validating the URL and every redirect,
/// enforcing `max_bytes`, and naming the file for the importer.
pub fn download_link(
    net: &Net,
    raw_url: &str,
    allow_private: bool,
    max_bytes: u64,
    on_progress: &mut dyn FnMut(u64, u64),
) -> Result<(Staged, PathBuf), String> {
    let mut current = validate_url(raw_url, allow_private)?;
    let mut answer = None;
    for _ in 0..=MAX_REDIRECTS {
        let a = net.get_no_redirect(current.as_str()).map_err(|e| e.message)?;
        if matches!(a.status, 301 | 302 | 303 | 307 | 308) {
            let Some(loc) = a.header("location") else {
                return Err(format!("HTTP {}", a.status));
            };
            let next = current.join(loc.trim()).map_err(|_| t("Нужна прямая https-ссылка", &[]))?;
            current = validate_url(next.as_str(), allow_private)?;
            continue;
        }
        answer = Some(a);
        break;
    }
    let a = answer.ok_or_else(|| t("Слишком много перенаправлений", &[]))?;
    if !a.ok() {
        return Err(format!("HTTP {}", a.status));
    }
    let total = a.header("content-length").and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(0);
    if total > max_bytes {
        return Err(t("Файл слишком большой (больше 2 ГБ)", &[]));
    }
    let disposition = a.header("content-disposition").map(str::to_string);
    let staged = mkdtemp("mm-link-")?;
    let tmp_path = staged.0.join("download.tmp");
    let mut head = Vec::with_capacity(8);
    {
        let mut out = File::create(&tmp_path).map_err(|e| e.to_string())?;
        let mut reader = a.into_reader();
        let mut buf = vec![0u8; 64 * 1024];
        let mut loaded: u64 = 0;
        loop {
            let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            loaded = loaded.saturating_add(n as u64);
            if loaded > max_bytes {
                return Err(t("Файл слишком большой (больше 2 ГБ)", &[]));
            }
            if head.len() < 8 {
                let take = (8 - head.len()).min(n);
                head.extend_from_slice(&buf[..take]);
            }
            out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            on_progress(loaded, total);
        }
        out.flush().map_err(|e| e.to_string())?;
    }
    let name = resolve_file_name(disposition.as_deref(), &current, &head)?;
    let final_path = staged.0.join(name);
    std::fs::rename(&tmp_path, &final_path).map_err(|e| e.to_string())?;
    Ok((staged, final_path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    use serde_json::{json, Value};

    use crate::owner::{Options, Owner, Shell};

    #[derive(Default)]
    struct Quiet {
        events: Mutex<Vec<Value>>,
    }
    impl Shell for Quiet {
        fn event(&self, _channel: &str, args: Vec<Value>) {
            self.events.lock().unwrap().extend(args);
        }
        fn request(&self, _method: &str, _args: Vec<Value>) -> Result<Value, String> {
            Ok(Value::Null)
        }
    }

    #[test]
    fn address_check_accepts_public_https_and_refuses_bad_urls() {
        let good = [
            "https://example.com/mod.vpk",
            "  https://cdn.example.org/files/my%20mod.zip?v=2  ",
            "https://8.8.8.8/pack.7z",
            "https://172.32.0.1/mod.rar",
            "https://[2606:4700:4700::1111]/mod.vpk",
            "https://localize.example.com/mod.vpk",
            "https://mylocalhost.example/mod.zip",
        ];
        for url in good {
            assert!(validate_url(url, false).is_ok(), "should accept: {url}");
        }

        let bad = [
            "",
            "   ",
            "not a url",
            "http://example.com/mod.vpk",
            "ftp://example.com/mod.vpk",
            "file:///C:/mods/mod.vpk",
            "javascript:alert(1)",
            "https://user:pass@example.com/mod.vpk",
            "https://user@example.com/mod.vpk",
            "https://:pass@example.com/mod.vpk",
            "https://localhost/mod.vpk",
            "https://LOCALHOST:8443/mod.vpk",
            "https://localhost./mod.vpk",
            "https://api.localhost/mod.vpk",
            "https://nas.local/mod.vpk",
            "https://nas.local./mod.vpk",
            "https://127.0.0.1/mod.vpk",
            "https://127.1.2.3/mod.vpk",
            "https://127.1/mod.vpk",
            "https://2130706433/mod.vpk",
            "https://10.0.0.1/mod.vpk",
            "https://172.16.0.1/mod.vpk",
            "https://172.31.255.254/mod.vpk",
            "https://192.168.1.1/mod.vpk",
            "https://169.254.169.254/latest/meta-data",
            "https://0.0.0.0/mod.vpk",
            "https://100.64.0.1/mod.vpk",
            "https://[::1]/mod.vpk",
            "https://[::]/mod.vpk",
            "https://[fe80::1]/mod.vpk",
            "https://[fc00::1]/mod.vpk",
            "https://[fd12:3456::1]/mod.vpk",
            "https://[::ffff:127.0.0.1]/mod.vpk",
            "https://[::ffff:10.0.0.1]/mod.vpk",
            "https://[::ffff:192.168.0.5]/mod.vpk",
            "https://[::ffff:169.254.169.254]/mod.vpk",
        ];
        for url in bad {
            assert!(validate_url(url, false).is_err(), "should refuse: {url}");
        }
    }

    #[test]
    fn name_and_ending_guess_handles_disposition_url_sanitization_and_magic_bytes() {
        let u = |s: &str| Url::parse(s).unwrap();

        assert_eq!(
            resolve_file_name(Some(r#"attachment; filename="cool_mod.vpk""#), &u("https://x.test/dl?id=1"), b"").unwrap(),
            "cool_mod.vpk"
        );
        assert_eq!(
            resolve_file_name(
                Some(r#"attachment; filename="fallback.zip"; filename*=UTF-8''%D0%BC%D0%BE%D0%B4%201.zip"#),
                &u("https://x.test/dl"),
                b""
            )
            .unwrap(),
            "мод 1.zip"
        );
        assert_eq!(
            resolve_file_name(None, &u("https://x.test/files/my%20mod.7z?token=abc"), b"").unwrap(),
            "my mod.7z"
        );
        assert_eq!(
            resolve_file_name(Some("attachment; filename=\"../../evil/a:b*c?d<e>f|g\x07.rar\""), &u("https://x.test/x"), b"")
                .unwrap(),
            "abcdefg.rar"
        );
        assert_eq!(
            resolve_file_name(None, &u("https://x.test/download"), b"PK\x03\x04rest").unwrap(),
            "download.zip"
        );
        assert_eq!(
            resolve_file_name(None, &u("https://x.test/download"), b"7z\xBC\xAF\x27\x1C\x00\x04").unwrap(),
            "download.7z"
        );
        assert_eq!(
            resolve_file_name(None, &u("https://x.test/download"), b"Rar!\x1a\x07\x00").unwrap(),
            "download.rar"
        );
        assert_eq!(
            resolve_file_name(None, &u("https://x.test/"), &[0x34, 0x12, 0xAA, 0x55, 0x02, 0x00]).unwrap(),
            "mod.vpk"
        );

        let err = resolve_file_name(None, &u("https://x.test/page.html"), b"<html>not a mod</html>").unwrap_err();
        assert!(err.contains(".vpk") && err.contains(".zip") && err.contains(".7z") && err.contains(".rar"), "{err}");

        assert!(crate::channel_args::check_args("mods:importUrl", &[json!("https://example.com/a.vpk")]).is_none());
        assert!(crate::channel_args::check_args("mods:importUrl", &[json!("")]).is_some());
        assert!(crate::channel_args::check_args("mods:importUrl", &[json!("a".repeat(2001))]).is_some());
        assert!(crate::channel_args::check_args("mods:importUrl", &[json!(123)]).is_some());
    }

    fn fake_host(routes: Vec<(String, String, Vec<u8>)>) -> String {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", server.local_addr().unwrap());
        std::thread::spawn(move || {
            for sock in server.incoming() {
                let Ok(mut sock) = sock else { continue };
                let mut raw = Vec::new();
                let mut buf = [0u8; 8192];
                loop {
                    let n = sock.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&buf[..n]);
                    if raw.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                let first = String::from_utf8_lossy(&raw);
                let path = first.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("/");
                if let Some((_, head, body)) = routes.iter().find(|(p, _, _)| p == path) {
                    let _ = sock.write_all(head.as_bytes());
                    let _ = sock.write_all(body);
                } else {
                    let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                }
            }
        });
        base
    }

    fn test_owner() -> (Arc<Owner>, PathBuf) {
        let root = std::env::temp_dir().join(format!("mm-import-url-{}", uuid::Uuid::new_v4().simple()));
        let (ud, game) = (root.join("ud"), root.join("game"));
        std::fs::create_dir_all(game.join("dota")).unwrap();
        std::fs::write(game.join("dota").join("pak01_dir.vpk"), b"").unwrap();
        std::fs::create_dir_all(&ud).unwrap();
        std::fs::write(ud.join("settings.json"), json!({ "dotaGamePath": game.to_string_lossy() }).to_string())
            .unwrap();
        let o = Owner::start(
            Options {
                user_data: ud.clone(),
                app_version: "9.9.9".into(),
                app_root: ud.clone(),
                downloads: ud,
                uninstall: false,
                system_languages: None,
                find_game: Box::new(|| None),
                dota_running: Box::new(|| false),
                now: crate::net_fetch::now_ms,
            },
            Arc::new(Quiet::default()),
        );
        (o, root)
    }

    #[test]
    fn full_import_from_local_fake_host_installs_zip_and_sniffed_vpk_and_rejects_junk() {
        let vpk = crate::vpk::build(&[crate::vpk::entry_at("materials/link_mod.vtex_c", b"hello".to_vec().into())]);
        let zip = crate::safe_zip::write_zip(&[("LinkMod/pak40_dir.vpk".into(), vpk.clone())]).unwrap();
        let junk = b"<html>nope</html>".to_vec();

        let base = fake_host(vec![
            (
                "/mod.zip".into(),
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Disposition: attachment; filename=\"cool_link.zip\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    zip.len()
                ),
                zip.clone(),
            ),
            (
                "/go".into(),
                "HTTP/1.1 302 Found\r\nLocation: /raw_download\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
                Vec::new(),
            ),
            (
                "/raw_download".into(),
                format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", vpk.len()),
                vpk,
            ),
            (
                "/junk".into(),
                format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", junk.len()),
                junk,
            ),
            (
                "/bad_redir".into(),
                "HTTP/1.1 302 Found\r\nLocation: https://user:pass@example.com/mod.vpk\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
                Vec::new(),
            ),
        ]);

        let (o, root) = test_owner();

        // 1. Zip downloaded and imported through import_paths
        let r = crate::owner_mods::import_url(&o, &format!("{base}/mod.zip"), true);
        assert!(r.get("error").is_none(), "zip import failed: {r}");
        assert_eq!(r["imported"].as_array().map(Vec::len), Some(1), "{r}");

        // 2. Redirect to extensionless URL whose VPK magic bytes are sniffed
        let r = crate::owner_mods::import_url(&o, &format!("{base}/go"), true);
        assert!(r.get("error").is_none(), "redirected vpk import failed: {r}");
        assert_eq!(r["imported"].as_array().map(Vec::len), Some(1), "{r}");

        // 3. Non-mod payload is rejected cleanly
        let r = crate::owner_mods::import_url(&o, &format!("{base}/junk"), true);
        assert!(r["error"].as_str().is_some_and(|e| e.contains(".vpk") && e.contains(".rar")), "{r}");

        // 4. Size cap enforced without writing past the limit
        let net = o.core().net.clone();
        let cap_err = download_link(&net, &format!("{base}/mod.zip"), true, 16, &mut |_, _| {}).err().unwrap();
        assert!(cap_err.contains("2 GB") || cap_err.contains("2 ГБ"), "{cap_err}");

        // 5. Redirect target is re-validated before following
        let redir_err = download_link(&net, &format!("{base}/bad_redir"), true, MAX_DOWNLOAD_BYTES, &mut |_, _| {})
            .err()
            .unwrap();
        assert!(!redir_err.is_empty());

        // 6. Production channel refuses local/http URLs
        let refused = o.invoke("mods:importUrl", &[json!(format!("{base}/mod.zip"))]).unwrap().unwrap();
        assert!(refused["error"].is_string(), "{refused}");

        let _ = std::fs::remove_dir_all(&root);
    }
}
