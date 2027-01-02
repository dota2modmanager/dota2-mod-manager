//! The core behind the window: mm-core's Owner, started as the Tauri shell started it
//! (src-tauri/src/backend.rs at e0168ae2), on the real app's user data. The window calls it by
//! channel name, as the web renderer did through window.api, and hears its events here.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use futures::channel::mpsc::{unbounded, UnboundedReceiver, UnboundedSender};
use mm_core::owner::{Options, Owner, Shell};
use serde_json::{json, Value};

/// One event of the core: `webContents.send(channel, ...args)` in the Electron app.
pub struct Event {
    pub channel: String,
    pub args: Vec<Value>,
}

/// What only the window's shell does: events go to the window, the shell's few requests are
/// answered here.
struct GpuiShell {
    events: UnboundedSender<Event>,
}

/// Spawns a desktop launcher with detached stdio and reaps it off-thread on Unix so it never
/// leaves zombie children behind.
fn spawn_launcher(cmd: &mut std::process::Command) -> Result<Value, String> {
    use std::process::Stdio;
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
    #[cfg(not(windows))]
    {
        let _ = std::thread::Builder::new().name("open-reap".into()).spawn(move || {
            let _ = child.wait();
        });
    }
    #[cfg(windows)]
    let _ = &mut child;
    Ok(Value::Null)
}

/// Opens a link or a path with what the system opens it with.
pub fn open_with_system(target: &str) -> Result<Value, String> {
    if target.trim().is_empty() {
        return Err("empty target".into());
    }
    #[cfg(windows)]
    if target.starts_with("steam://")
        && let Some(steam) = mm_core::steam::steam_for_a_lost_link()
    {
        log::info!("nothing opens steam:// links here: starting {} itself", steam.display());
        return spawn_launcher(std::process::Command::new(steam).args(["--", target]));
    }
    #[cfg(windows)]
    let mut cmd = explorer(target);
    #[cfg(not(windows))]
    let mut cmd = {
        let mut c = std::process::Command::new(if cfg!(target_os = "macos") { "open" } else { "xdg-open" });
        c.arg(target);
        c
    };
    spawn_launcher(&mut cmd)
}

/// Explorer takes its command line apart at `=` and `,`, and what it cannot make out opens the
/// Documents folder: Discord's sign-in address did. In quotes the target is one word. Command
/// itself quotes only what has a space.
#[cfg(windows)]
fn explorer(target: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut c = std::process::Command::new("explorer");
    c.raw_arg(format!("\"{}\"", target.replace('"', "%22")));
    c
}

/// Opens the folder containing `target` (selecting the file in Finder on macOS).
fn reveal_in_folder(target: &str) -> Result<Value, String> {
    if target.trim().is_empty() {
        return Err("empty target".into());
    }
    let path = std::path::Path::new(target);
    #[cfg(target_os = "macos")]
    {
        let mut c = std::process::Command::new("open");
        if !path.is_dir() {
            c.arg("-R");
        }
        c.arg(target);
        return spawn_launcher(&mut c);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let folder = if path.is_dir() {
            target.to_string()
        } else {
            path.parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        open_with_system(&folder)
    }
}

impl Shell for GpuiShell {
    fn event(&self, channel: &str, args: Vec<Value>) {
        let _ = self.events.unbounded_send(Event { channel: channel.to_string(), args });
    }

    fn request(&self, method: &str, args: Vec<Value>) -> Result<Value, String> {
        let first = args.first().and_then(Value::as_str).unwrap_or("");
        match method {
            "shell.openExternal" | "shell.openPath" => open_with_system(first),
            "shell.showItemInFolder" => reveal_in_folder(first),
            // the window's own thread does these two (main.rs on_event, uninstall_window.rs)
            "win.show" | "app.exit" => {
                self.event(method, args);
                Ok(Value::Null)
            }
            // match mode's heads-up; what the window's thread has to do comes to it as an event
            "app.notify" => crate::match_note::show(args, |args| self.event(method, args)),
            "app.notifyUpdate" => crate::match_note::update(args, |args| self.event(method, args)),
            "app.updateInstall" => crate::update::press(self.events.clone()),
            "app.notifyHide" => crate::match_note::hide(|args| self.event(method, args)),
            // shown is in front already
            "win.focus" | "win.flash" => Ok(Value::Null),
            "win.isMaximized" => Ok(json!(false)),
            "dialog.open" => Ok(open_dialog(args.first().unwrap_or(&Value::Null))),
            "dialog.save" => Ok(save_dialog(args.first().unwrap_or(&Value::Null))),
            _ => Err(format!("{method} is not in the GPUI window yet")),
        }
    }
}

/// Electron's dialog options (title, filters, defaultPath) on a native dialog.
fn dialog_of(opts: &Value) -> rfd::FileDialog {
    let mut d = rfd::FileDialog::new();
    if let Some(t) = opts["title"].as_str() {
        d = d.set_title(t);
    }
    for f in opts["filters"].as_array().into_iter().flatten() {
        let ext: Vec<&str> = f["extensions"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|e| *e != "*").collect();
        if !ext.is_empty() {
            d = d.add_filter(f["name"].as_str().unwrap_or(""), &ext);
        }
    }
    if let Some(p) = opts["defaultPath"].as_str().map(std::path::Path::new) {
        match (p.parent().filter(|d| d.is_dir()), p.file_name()) {
            (Some(dir), Some(name)) if !p.is_dir() => d = d.set_directory(dir).set_file_name(name.to_string_lossy()),
            (None, Some(name)) if !p.is_dir() => d = d.set_file_name(name.to_string_lossy()),
            _ if p.is_dir() => d = d.set_directory(p),
            _ => {}
        }
    }
    d
}

/// `dialog.showOpenDialog`: { canceled, filePaths }, as Electron answers it.
fn open_dialog(opts: &Value) -> Value {
    let props: Vec<&str> = opts["properties"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let d = dialog_of(opts);
    let paths: Vec<PathBuf> = if props.contains(&"openDirectory") {
        if props.contains(&"multiSelections") { d.pick_folders().unwrap_or_default() } else { d.pick_folder().into_iter().collect() }
    } else if props.contains(&"multiSelections") {
        d.pick_files().unwrap_or_default()
    } else {
        d.pick_file().into_iter().collect()
    };
    let list: Vec<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    json!({ "canceled": list.is_empty(), "filePaths": list })
}

/// `dialog.showSaveDialog`: { canceled, filePath }.
fn save_dialog(opts: &Value) -> Value {
    match dialog_of(opts).save_file() {
        Some(p) => json!({ "canceled": false, "filePath": p.to_string_lossy() }),
        None => json!({ "canceled": true }),
    }
}

fn downloads() -> PathBuf {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);
    home.map(|h| h.join("Downloads")).unwrap_or_default()
}

/// How the core is started: by the window, a command line or the uninstaller's run (`uninstall`).
pub fn options(user_data: PathBuf, uninstall: bool) -> Options {
    let first_run = !user_data.join("settings.json").exists();
    Options {
        user_data,
        app_version: crate::place::version(),
        app_root: crate::place::app_root(),
        downloads: downloads(),
        uninstall,
        system_languages: first_run.then(|| vec!["en".to_string()]),
        // a jailed run (--write-jail) keeps the game its settings name, never the one Steam has
        find_game: Box::new(|| {
            if mm_core::write_jail::roots().is_empty() { mm_core::steam::find_dota_game_path() } else { None }
        }),
        // a jailed run is told of an open game by a file, `MM_TEST_DOTA_OPEN`, for as long as it is there
        dota_running: match std::env::var_os("MM_TEST_DOTA_OPEN").filter(|_| !mm_core::write_jail::roots().is_empty()) {
            Some(file) => Box::new(move || std::path::Path::new(&file).exists()),
            None => Box::new(mm_core::game_watch::dota_is_running),
        },
        now: mm_core::net_fetch::now_ms,
    }
}

#[derive(Clone)]
pub struct Backend {
    owner: Arc<OnceLock<Arc<Owner>>>,
    events: UnboundedSender<Event>,
}

impl Backend {
    /// Starts the owner on a thread of its own (its start reads the game and the settings) and
    /// hands back where its events arrive.
    pub fn start() -> (Backend, UnboundedReceiver<Event>) {
        Backend::start_as(false)
    }

    /// The same for the uninstaller's run: the owner answers the removal's channels and watches nothing.
    pub fn start_removal() -> (Backend, UnboundedReceiver<Event>) {
        Backend::start_as(true)
    }

    fn start_as(uninstall: bool) -> (Backend, UnboundedReceiver<Event>) {
        let (tx, rx) = unbounded();
        let events = tx.clone();
        let cell: Arc<OnceLock<Arc<Owner>>> = Arc::new(OnceLock::new());
        let set = cell.clone();
        let user_data = crate::data::real_user_data();
        let _ = mm_core::owner::core_watch::spawn_named("owner-start", move || {
            let owner = Owner::start(options(user_data, uninstall), Arc::new(GpuiShell { events: tx.clone() }));
            // answered from here on: the watchers below take a while to start, and the window's
            // first calls (the catalog) wait for nothing of theirs
            let _ = set.set(owner.clone());
            if uninstall {
                return;
            }
            // what the Tauri shell started after the owner
            mm_core::owner_watch::start(&owner);
            mm_core::owner_watch::start_patch(&owner);
            mm_core::owner_start::refresh(&owner);
            mm_core::owner_presence::start(&owner);
            mm_core::owner_match::start(&owner);
            // it may have changed what the window was already told (the listener opened, a hero kept
            // from a match that is over let go), and says nothing of it itself
            if let Some(Ok(state)) = owner.invoke("match:state", &[json!(false)])
                && state["off"] != true
            {
                let _ = tx.unbounded_send(Event { channel: "match:changed".to_string(), args: vec![state] });
            }
            crate::update::start(&owner, tx);
        });
        (Backend { owner: cell, events }, rx)
    }

    /// Something for the window's own thread, from any other.
    pub fn tell(&self, channel: &str) {
        let _ = self.events.unbounded_send(Event { channel: channel.to_string(), args: vec![] });
    }

    /// The core itself, for the 3D view (hero3d.rs), which asks it what the hero wears. Blocks
    /// until the owner has started: called off the window's thread.
    pub fn owner(&self) -> Arc<Owner> {
        self.owner.wait().clone()
    }

    /// `window.api.<group>.<name>(...args)` with the raw JSON answer (still unpacking `$large`
    /// payloads): used by channels that return state fields alongside `"error"` (e.g. `{ already }`,
    /// `{ state: "failed", error }`, `{ marks, error }`).
    pub fn call_raw(&self, channel: &str, args: Vec<Value>) -> Result<Value, String> {
        let owner = self.owner.wait();
        match owner.invoke(channel, &args) {
            None => Err(format!("No handler registered for '{channel}'")),
            Some(Err(e)) => Err(e),
            Some(Ok(v)) => Ok(unpack_large(v, &mut |id, offset| owner.core().large.slice(id, offset))),
        }
    }

    /// `window.api.<group>.<name>(...args)`: blocks until the owner has started and answered, so
    /// it is called off the window's thread. An answer `{ error }` comes back as Err.
    pub fn call(&self, channel: &str, args: Vec<Value>) -> Result<Value, String> {
        self.call_raw(channel, args).and_then(error_out)
    }
}

/// An answer `{ error }` as the error it is.
pub fn error_out(v: Value) -> Result<Value, String> {
    match v.get("error").and_then(Value::as_str) {
        Some(e) => Err(e.to_string()),
        None => Ok(v),
    }
}

/// Reassembles `{ "$large": id, "size": n, "text": bool }` placeholders left by mm-core's
/// `LargeAnswers::pack` (used by `catalog:modSound`, `catalog:modMovie`, `preview3d:*`).
fn unpack_large(v: Value, slice: &mut impl FnMut(u64, usize) -> Option<Vec<u8>>) -> Value {
    match v {
        Value::Object(ref o) if o.len() == 3 && o.contains_key("$large") && o.contains_key("size") && o.contains_key("text") => {
            let Some(id) = o["$large"].as_u64() else { return v };
            let size = o["size"].as_u64().unwrap_or(0) as usize;
            let text = o["text"].as_bool().unwrap_or(false);
            let mut buf = Vec::with_capacity(size);
            while buf.len() < size {
                match slice(id, buf.len()) {
                    Some(chunk) if !chunk.is_empty() => buf.extend_from_slice(&chunk),
                    _ => break,
                }
            }
            if text {
                Value::String(String::from_utf8_lossy(&buf).into_owned())
            } else {
                use base64::Engine;
                json!({ "$b64": base64::engine::general_purpose::STANDARD.encode(&buf) })
            }
        }
        Value::Array(a) => Value::Array(a.into_iter().map(|x| unpack_large(x, slice)).collect()),
        Value::Object(o) => Value::Object(o.into_iter().map(|(k, x)| (k, unpack_large(x, slice))).collect()),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    #[cfg(windows)]
    #[test]
    fn an_address_reaches_explorer_as_one_word() {
        let said = |target: &str| super::explorer(target).get_args().map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>();
        let login = "https://a.example/auth/login?return=http%3A%2F%2F127.0.0.1%3A53174%2Fcallback%3Fstate%3Dab12";
        assert_eq!(said(login), [format!("\"{login}\"")]);
        assert_eq!(said(r"C:\Games\a,b=c"), [r#""C:\Games\a,b=c""#]);
        assert_eq!(said("https://a.example/\" /root"), ["\"https://a.example/%22 /root\""]);
    }

    use super::*;

    #[test]
    fn empty_open_targets_are_rejected_without_spawning() {
        assert!(open_with_system("").is_err());
        assert!(open_with_system("   ").is_err());
        assert!(reveal_in_folder("").is_err());
    }

    #[test]
    fn large_answers_are_reassembled_into_b64_and_strings() {
        let big = vec![42u8; 1024 * 1024 + 7];
        let text = "hello-world".to_string();
        let packed = json!({
            "bytes": { "$large": 1, "size": big.len(), "text": false },
            "note": { "$large": 2, "size": text.len(), "text": true },
            "plain": 3
        });
        let out = unpack_large(packed, &mut |id, off| match id {
            1 => {
                let end = (off + 500_000).min(big.len());
                Some(big[off..end].to_vec())
            }
            2 => Some(text.as_bytes()[off..].to_vec()),
            _ => None,
        });
        use base64::Engine;
        let got = base64::engine::general_purpose::STANDARD.decode(out["bytes"]["$b64"].as_str().unwrap()).unwrap();
        assert_eq!(got, big);
        assert_eq!(out["note"].as_str(), Some("hello-world"));
        assert_eq!(out["plain"], 3);
    }
}
