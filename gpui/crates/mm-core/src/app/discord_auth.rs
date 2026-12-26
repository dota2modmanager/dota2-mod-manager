//! Sign in with Discord, without a server of our own.
//!
//! Discord's implicit grant hands the access token straight to the redirect, so a desktop app can
//! identify a user with nothing but a public client id. The token arrives in the URL fragment,
//! which browsers do not send to the server, so the loopback page hands it back with a fetch. It
//! is used once, to read the account's name and picture, and dropped: nothing long-lived is kept.
//!
//! The same loopback page also takes the catalog's account service back (catalog/social.rs), whose
//! answer puts the app's state in the query and its own session token in the fragment.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::i18n::t;
use crate::net_fetch::Net;

/// Public by design in OAuth2: it names the app and ships in every request. There is no secret.
pub const CLIENT_ID: &str = "1529830456697163867";
/// Discord matches redirect URIs exactly, so the port cannot be random.
pub const PORT: u16 = 53174;
const HOST: &str = "127.0.0.1";
const TIMEOUT: Duration = Duration::from_secs(3 * 60);
const AVATAR_MAX: usize = 256 * 1024;
const BODY_MAX: usize = 4096;

/// Whether this build carries an application id to sign in with.
pub fn is_configured() -> bool {
    !CLIENT_ID.is_empty()
}

// served on the loopback: posts the query and the fragment back to us, the token being in either
const CALLBACK_PAGE: &str = r#"<!doctype html><meta charset="utf-8"><title>Dota 2 Mod Manager</title>
<style>body{font:15px/1.6 system-ui,sans-serif;background:#0e0e14;color:#e8e6f0;display:grid;place-items:center;height:100vh;margin:0}
.b{text-align:center;max-width:420px;padding:28px}.m{color:#a99ee0}</style>
<div class="b"><h2 id="h"></h2><p class="m" id="p"></p></div>
<script>
  var f = [location.search.slice(1), location.hash.slice(1)].filter(Boolean).join('&');
  var ru = /^(ru|uk|be|kk)/.test(navigator.language || '');
  function say(russian, english) {
    var words = ru ? russian : english;
    document.getElementById('h').textContent = words[0];
    document.getElementById('p').textContent = words[1];
  }
  say(['Входим…', 'Не закрывай эту вкладку.'], ['Signing in…', 'Keep this tab open.']);
  var ok = /(^|&)(access_token|d2pfx_token)=/.test(f);
  fetch('/token', { method: 'POST', body: f, keepalive: true }).then(function () {
    if (ok) say(['Готово', 'Можно закрыть эту вкладку и вернуться в Mod Manager.'], ['Done', 'You can close this tab and go back to Mod Manager.']);
    else say(['Не получилось', 'Вход не прошёл. Вернись в Mod Manager: там написано, почему.'], ['That did not work', 'Go back to Mod Manager: it says why.']);
  }, function () {
    say(['Не получилось', 'Mod Manager не ответил. Вернись в него и нажми «Войти» ещё раз.'], ['That did not work', 'Mod Manager did not answer. Go back to it and press Sign in again.']);
  });
</script>"#;

/// Where sign-in goes: the loopback port and Discord's two hosts. Tests point them elsewhere.
pub struct Endpoints {
    pub port: u16,
    pub authorize: String,
    pub api: String,
    pub cdn: String,
    pub timeout: Duration,
}

impl Default for Endpoints {
    fn default() -> Self {
        Endpoints {
            port: PORT,
            authorize: "https://discord.com/oauth2/authorize".into(),
            api: "https://discord.com/api/v10".into(),
            cdn: "https://cdn.discordapp.com".into(),
            timeout: TIMEOUT,
        }
    }
}

fn respond(sock: &mut TcpStream, code: u16, body: &str) {
    let status = match code {
        200 => "OK",
        204 => "No Content",
        _ => "Not Found",
    };
    let head = if code == 204 {
        format!("HTTP/1.1 204 {status}\r\nconnection: close\r\n\r\n")
    } else {
        format!(
            "HTTP/1.1 {code} {status}\r\ncontent-type: text/html; charset=utf-8\r\ncache-control: no-store\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
            body.len()
        )
    };
    let _ = sock.write_all(head.as_bytes());
    if code != 204 {
        let _ = sock.write_all(body.as_bytes());
    }
}

/// One request: its method, its path and its body, or None for one too big, broken or too slow. The
/// whole of it has `total` to arrive, not each read: a client that sends a byte every few seconds
/// would otherwise hold whoever serves the port for as long as it likes. Dota's match reports come
/// through here too (game/gsi.rs), with a cap of their own.
pub(crate) fn read_request(
    sock: &mut TcpStream,
    body_max: usize,
    total: Duration,
) -> Option<(String, String, Vec<u8>)> {
    let end = Instant::now() + total;
    // one read, given only the time that is left
    let read = |sock: &mut TcpStream, chunk: &mut [u8]| -> Option<usize> {
        let left = end.checked_duration_since(Instant::now()).filter(|d| !d.is_zero())?;
        sock.set_read_timeout(Some(left)).ok()?;
        sock.read(chunk).ok()
    };
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    let head_end = loop {
        if let Some(i) = memchr::memmem::find(&buf, b"\r\n\r\n") {
            break i;
        }
        if buf.len() > 16 * 1024 {
            return None;
        }
        let n = read(sock, &mut chunk)?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, target) = (first.next()?.to_string(), first.next()?.to_string());
    let length: usize = lines
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.trim().parse().ok())
        .unwrap_or(0);
    if length > body_max {
        return None;
    }
    let mut body = buf[head_end + 4..].to_vec();
    while body.len() < length {
        let n = read(sock, &mut chunk)?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(length);
    let path = target.split(['?', '#']).next().unwrap_or("").to_string();
    Some((method, path, body))
}

/// The loopback listener, open before the browser is sent off, so the redirect finds it.
pub fn listen(port: u16) -> Result<TcpListener, String> {
    TcpListener::bind((HOST, port)).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AddrInUse {
            t("Порт {0} занят — закрой другой вход и попробуй снова", &[json!(port)])
        } else {
            e.to_string()
        }
    })
}

/// Wait on the loopback for Discord to come back: the access token, or why there is none.
pub fn await_token(listener: TcpListener, state: &str, timeout: Duration) -> Result<String, String> {
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let until = Instant::now() + timeout;
    let (tell, told) = std::sync::mpsc::channel();
    loop {
        if let Ok(answer) = told.try_recv() {
            return answer;
        }
        if Instant::now() >= until {
            return Err(t("Вход занял слишком много времени", &[]));
        }
        let mut sock = match listener.accept() {
            Ok((s, _)) => s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(30));
                continue;
            }
            Err(e) => return Err(e.to_string()),
        };
        // a browser opens connections ahead of need and says nothing on them: one of those must not
        // hold up the token, or a tab closed meanwhile takes it along
        let (tell, state) = (tell.clone(), state.to_string());
        std::thread::spawn(move || {
            let _ = sock.set_nonblocking(false);
            if let Some(answer) = serve(&mut sock, &state) {
                let _ = tell.send(answer);
            }
        });
    }
}

/// One connection of the browser's: the page, or the token the page hands back.
fn serve(sock: &mut TcpStream, state: &str) -> Option<Result<String, String>> {
    let (method, path, body) = read_request(sock, BODY_MAX, Duration::from_secs(5))?;
    match (method.as_str(), path.as_str()) {
        ("GET", "/callback") => respond(sock, 200, CALLBACK_PAGE),
        ("POST", "/token") => {
            respond(sock, 204, "");
            let q: Vec<(String, String)> = url::form_urlencoded::parse(&body).into_owned().collect();
            let get = |k: &str| q.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
            if get("state").as_deref() != Some(state) {
                return Some(Err(t("Ответ Discord не совпал с запросом", &[])));
            }
            return Some(match get("access_token").or_else(|| get("d2pfx_token")).filter(|x| !x.is_empty()) {
                Some(token) => Ok(token),
                None => Err(get("d2pfx_err")
                    .map(|code| crate::social::sign_in_error(&code))
                    .or_else(|| get("error_description").filter(|x| !x.is_empty()))
                    .unwrap_or_else(|| t("Discord не выдал токен", &[]))),
            });
        }
        _ => respond(sock, 404, "Not found"),
    }
    None
}

/// The address the browser is sent to.
pub fn authorize_url(base: &str, state: &str, port: u16) -> String {
    let redirect = format!("http://{HOST}:{port}/callback");
    let q = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("response_type", "token")
        .append_pair("client_id", CLIENT_ID)
        .append_pair("redirect_uri", &redirect)
        // name and avatar, nothing else: no email, no servers
        .append_pair("scope", "identify")
        .append_pair("state", state)
        .append_pair("prompt", "consent")
        .finish();
    format!("{base}?{q}")
}

/// Discord's avatar CDN is not in the window's CSP, and should not be: the picture once, as a data URI.
fn avatar_data_uri(net: &Net, cdn: &str, user: &Value) -> Value {
    let id = crate::js::string(user.get("id").unwrap_or(&Value::Null));
    let Some(avatar) = user.get("avatar").filter(|a| crate::js::truthy(a)).map(crate::js::string) else {
        return Value::Null;
    };
    picture_data_uri(net, &format!("{cdn}/avatars/{id}/{avatar}.png?size=64"))
}

/// A picture on Discord's CDN, once, as a data URI; null when it cannot be had or is too big.
pub fn picture_data_uri(net: &Net, url: &str) -> Value {
    match net.direct("GET", url, &[], None, 15000) {
        Ok((status, body)) if (200..300).contains(&status) && body.len() <= AVATAR_MAX => {
            use base64::Engine;
            json!(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(body)))
        }
        _ => Value::Null,
    }
}

/// Opens the browser (`open`), waits for the redirect, and answers who signed in: id, name, avatar.
pub fn sign_in(net: &Net, at: &Endpoints, open: &dyn Fn(&str) -> Result<(), String>) -> Result<Value, String> {
    if !is_configured() {
        return Err(t("Вход через Discord пока не настроен в этой сборке", &[]));
    }
    let state = uuid::Uuid::new_v4().simple().to_string();
    let listener = listen(at.port)?;
    open(&authorize_url(&at.authorize, &state, at.port))?;
    let token = await_token(listener, &state, at.timeout)?;
    let auth = format!("Bearer {token}");
    let (status, body) = net
        .direct("GET", &format!("{}/users/@me", at.api), &[("authorization", &auth)], None, 15000)
        .map_err(|e| e.message)?;
    if !(200..300).contains(&status) {
        return Err(t("Discord не отдал профиль (HTTP {0})", &[json!(status)]));
    }
    let user: Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    // the token has done its one job; it is never written to disk
    let name = ["global_name", "username"]
        .iter()
        .find_map(|k| user.get(*k).filter(|v| crate::js::truthy(v)))
        .map(crate::js::string)
        .unwrap_or_default();
    Ok(json!({
        "id": crate::js::string(user.get("id").unwrap_or(&Value::Null)),
        "username": crate::js::slice_utf16(&name, 80),
        "avatar": avatar_data_uri(net, &at.cdn, &user),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_browser_is_sent_with_the_state_and_the_loopback_redirect() {
        let u = authorize_url("https://discord.com/oauth2/authorize", "ab12", 53174);
        assert_eq!(
            u,
            "https://discord.com/oauth2/authorize?response_type=token&client_id=1529830456697163867&redirect_uri=http%3A%2F%2F127.0.0.1%3A53174%2Fcallback&scope=identify&state=ab12&prompt=consent"
        );
    }

    /// Any page open in the browser can post to the loopback port while a sign-in waits.
    #[test]
    fn a_token_that_answers_somebody_elses_request_is_refused() {
        let answer = |body: &'static str| {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let at = listener.local_addr().unwrap();
            let page = std::thread::spawn(move || {
                let mut s = TcpStream::connect(at).unwrap();
                write!(s, "POST /token HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
                let _ = s.read(&mut [0u8; 256]);
            });
            let got = await_token(listener, "ab12", Duration::from_secs(10));
            page.join().unwrap();
            got
        };
        assert_eq!(answer("state=ab12&access_token=tok").as_deref(), Ok("tok"));
        assert!(answer("state=other&access_token=tok").is_err());
        assert!(answer("access_token=tok").is_err());
        assert!(answer("state=ab12").is_err());
    }

    /// Browsers connect ahead of need and stay silent: the token came five seconds late behind one.
    #[test]
    fn a_silent_connection_does_not_hold_up_the_token() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        let _silent = TcpStream::connect(at).unwrap();
        let mut page = TcpStream::connect(at).unwrap();
        page.write_all(b"POST /token HTTP/1.1\r\nContent-Length: 27\r\n\r\nstate=ab12&access_token=tok").unwrap();
        let from = Instant::now();
        assert_eq!(await_token(listener, "ab12", Duration::from_secs(10)).as_deref(), Ok("tok"));
        assert!(from.elapsed() < Duration::from_secs(3), "{:?}", from.elapsed());
    }
}
