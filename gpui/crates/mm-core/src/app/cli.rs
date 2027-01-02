//! The command line (issue #436): the mods and presets with no window. For scripts, LAN setups and
//! Steam Deck desktop mode.
//!
//!   dota2-mod-manager --list                        every mod in My mods, on or off
//!   dota2-mod-manager --search "<words>"            the catalog's mods with those words in the name
//!   dota2-mod-manager --install "<mod>"             a catalog mod, a file on the disk or a link to one
//!   dota2-mod-manager --enable "<mod>"              a mod of My mods on
//!   dota2-mod-manager --disable "<mod>"             off, kept in My mods
//!   dota2-mod-manager --remove "<mod>"              out of My mods and of the game
//!   dota2-mod-manager --disable-all                 every mod and look off, kept in My mods
//!   dota2-mod-manager --presets                     the saved presets
//!   dota2-mod-manager --apply "<preset>"            a saved preset by its name, or a d2mm://preset/ link
//!
//! A mod is named as --list and --search print it: "Name", "Name (Style)", or "category/Name" where
//! two categories have one of that name. Capitals do not matter. A name that fits several mods
//! touches none of them.
//!
//! `--headless` may go along with any of them and changes nothing: none of them opens a window.
//! The run goes through the owner the window talks to (owner_presets' flow, the installer, the
//! library), so the write jail, the file journal and the remote switches hold here too. The owner's
//! start puts the game folder right first (game_upkeep), the way a window would find it.
//!
//! Exit codes: 0 done; 1 failed, one line on stderr; 2 done without some of it, one line per thing
//! left out; 3 the app is already open; 64 a command line it does not understand. The shell
//! (src-tauri/src/command_line.rs) answers 3 itself, before anything is started.

use std::sync::Arc;

use serde_json::{json, Value};

use crate::build_undo::touches_schema;
use crate::file_tx::FileTx;
use crate::js::{string, truthy};
use crate::overlays::files_of;
use crate::owner::{Options, Owner, Shell};

/// Exit code: done.
pub const OK: i32 = 0;
/// Exit code: failed, one line on stderr.
pub const FAILED: i32 = 1;
/// Exit code: done without some of it, one stderr line per thing left out.
pub const PARTLY: i32 = 2;
/// Exit code: the app is already open and holds the library.
pub const BUSY: i32 = 3;
/// Exit code: a command line it does not understand.
pub const USAGE: i32 = 64;

const USAGE_LINE: &str = "usage: --list | --search <words> | --install <mod, file or link> | --enable <mod> | --disable <mod> | --remove <mod> | --disable-all | --presets | --apply <preset or d2mm://preset/... link> [--headless]";

/// What a second copy started with a command says before it goes.
pub const BUSY_LINE: &str = "Dota 2 Mod Manager is already open: close it, then run the command again";

/// What the command line asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Apply(String),
    List,
    DisableAll,
    Presets,
    Search(String),
    Install(String),
    /// a mod of My mods, on or off
    Switch(String, bool),
    Remove(String),
}

/// How a command is made of the word after it.
type Make = fn(String) -> Command;

/// A command that takes a word after it, and what it says when the word is missing.
fn with_word(flag: &str) -> Option<(Make, &'static str)> {
    Some(match flag {
        "--apply" => (Command::Apply, "a preset link or name"),
        "--search" => (Command::Search, "words to look for"),
        "--install" => (Command::Install, "a mod's name, a file or a link"),
        "--enable" => (|w| Command::Switch(w, true), "a mod's name"),
        "--disable" => (|w| Command::Switch(w, false), "a mod's name"),
        "--remove" => (Command::Remove, "a mod's name"),
        _ => return None,
    })
}

/// A command line read: a command to run, or why it cannot be run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed {
    Run(Command),
    Usage(String),
}

/// The command in a command line, None when it holds none (an ordinary start), or why it cannot
/// be run. Everything else on the line (--write-jail, --user-data-dir, a clicked d2mm:// link) is
/// left to whoever reads it.
pub fn command(argv: &[String]) -> Option<Parsed> {
    let mut found = Vec::new();
    let mut headless = false;
    let mut i = 0;
    while i < argv.len() {
        let a = argv[i].as_str();
        if a == "--help" {
            return Some(Parsed::Usage(USAGE_LINE.into()));
        } else if a == "--list" {
            found.push(Command::List);
        } else if a == "--disable-all" {
            found.push(Command::DisableAll);
        } else if a == "--presets" {
            found.push(Command::Presets);
        } else if a == "--headless" {
            headless = true;
        } else {
            let (flag, glued) = a.split_once('=').map_or((a, None), |(f, w)| (f, Some(w)));
            if let Some((make, needs)) = with_word(flag) {
                if glued.is_none() {
                    i += 1;
                }
                let word = glued.or_else(|| argv.get(i).map(String::as_str)).map(str::trim);
                match word.filter(|w| !w.is_empty() && !w.starts_with("--")) {
                    Some(w) => found.push(make(w.to_string())),
                    None => return Some(Parsed::Usage(format!("{flag} needs {needs}. {USAGE_LINE}"))),
                }
            }
        }
        i += 1;
    }
    match found.len() {
        0 if headless => Some(Parsed::Usage(format!("--headless alone has nothing to do. {USAGE_LINE}"))),
        0 => None,
        1 => found.pop().map(Parsed::Run),
        _ => Some(Parsed::Usage(format!("one command at a time. {USAGE_LINE}"))),
    }
}

/// Where the run's lines go: stdout for answers, stderr for what went wrong.
pub trait Io: Send + Sync {
    fn out(&self, line: &str);
    fn err(&self, line: &str);
}

/// The process's own stdout and stderr.
pub struct Stdio;

impl Io for Stdio {
    fn out(&self, line: &str) {
        use std::io::Write;
        let mut o = std::io::stdout().lock();
        let _ = writeln!(o, "{line}");
        let _ = o.flush();
    }
    fn err(&self, line: &str) {
        use std::io::Write;
        let _ = writeln!(std::io::stderr().lock(), "{line}");
    }
}

/// The owner's shell with no window: what the window shows on its progress bar is said as it
/// happens, and anything that needs a window is refused.
pub struct CliShell(pub Arc<dyn Io>);

impl Shell for CliShell {
    fn event(&self, channel: &str, args: Vec<Value>) {
        let Some(evt) = args.first().filter(|_| channel == "progress") else { return };
        if evt.get("type").and_then(Value::as_str) == Some("stage") {
            self.0.out(&format!("{}: {}", text(evt.get("label")), text(evt.get("stage"))));
        }
    }

    fn request(&self, method: &str, _args: Vec<Value>) -> Result<Value, String> {
        match method {
            // a link routed to a window that is not there: nothing to show
            "win.show" | "win.focus" => Ok(Value::Null),
            _ => Err(format!("{method}: there is no window on the command line")),
        }
    }
}

/// `${x}` in a JavaScript template: a missing value is "undefined".
fn text(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::String(s)) => s.clone(),
        Some(v) => string(v),
    }
}

/// The first line of an error, as the window's toast would lead with it.
fn first_line(e: &str) -> &str {
    e.split('\n').next().unwrap_or("")
}

/// The error of an answer, when it is one.
fn error_of(v: &Value) -> Option<String> {
    v.get("error").filter(|e| truthy(e)).map(|e| text(Some(e)))
}

/// A mod as the lists name it: "Name" or "Name (Style)".
fn label(m: &Value) -> String {
    let style = m.get("styleLabel").filter(|s| truthy(s)).map(|s| format!(" ({})", text(Some(s))));
    format!("{}{}", text(m.get("name")), style.unwrap_or_default())
}

/// The one mod a word names among these, or why there is none to take.
fn named<'a>(mods: impl Iterator<Item = &'a Value>, word: &str) -> Result<&'a Value, String> {
    let want = word.trim().to_lowercase();
    let full = |m: &Value| format!("{}/{}", text(m.get("categoryId")), label(m));
    let mut hits: Vec<&Value> =
        mods.filter(|m| label(m).to_lowercase() == want || full(m).to_lowercase() == want).collect();
    match hits.len() {
        0 => Err(format!("no mod is named \"{word}\"")),
        1 => Ok(hits.remove(0)),
        _ => {
            let mut names: Vec<String> = hits.iter().map(|m| full(m)).collect();
            names.sort();
            names.dedup();
            Err(format!("\"{word}\" fits {} mods: {}", hits.len(), names.join(", ")))
        }
    }
}

/// A channel of the owner asked as the window asks it: its answer, or its error's first line.
fn ask(o: &Owner, channel: &str, args: &[Value]) -> Result<Value, String> {
    let v = o.invoke(channel, args).unwrap_or_else(|| Err(format!("no channel {channel}")))?;
    match error_of(&v) {
        Some(e) => Err(first_line(&e).to_string()),
        None => Ok(v),
    }
}

/// A mod put in from wherever the word leads: a link, a file on the disk, or the catalog.
fn install(o: &Owner, word: &str) -> Result<(String, Vec<String>), String> {
    let taken = if word.starts_with("https://") || word.starts_with("http://") {
        ask(o, "mods:importUrl", &[json!(word)])?
    } else if std::path::Path::new(word).exists() {
        // the owner runs in a folder of its own: a path of the caller's folder is made whole here
        let path = std::path::absolute(word).map_err(|e| e.to_string())?;
        ask(o, "mods:importPaths", &[json!([path.to_string_lossy()])])?
    } else {
        let catalog = crate::owner_presets::catalog_index(o);
        let hit = named(catalog.all(), word)?;
        ask(o, "mods:install", std::slice::from_ref(hit))?;
        return Ok((label(hit), vec![]));
    };
    let all = |key: &str| taken.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    let errors: Vec<String> =
        all("errors").iter().map(|e| format!("{}: {}", text(e.get("name")), text(e.get("error")))).collect();
    let names: Vec<String> = all("imported").iter().map(label).collect();
    if names.is_empty() {
        return Err(errors.first().cloned().unwrap_or_else(|| "no mod was found there".into()));
    }
    Ok((names.join(", "), errors))
}

/// Run one command to the end over a started owner, the item table included.
/// Returns the exit code.
pub fn run(o: &Owner, cmd: &Command, io: &dyn Io) -> i32 {
    let finish = |errors: &[String]| {
        o.settled();
        for e in errors {
            io.err(e);
        }
        if errors.is_empty() {
            OK
        } else {
            PARTLY
        }
    };
    let applied = |name: &str, r: &Value| {
        io.out(&format!("applied \"{name}\": {} mods", text(r.get("installed"))));
        let errors = r.get("errors").and_then(Value::as_array);
        finish(&errors.map(|a| a.iter().map(|e| text(Some(e))).collect::<Vec<_>>()).unwrap_or_default())
    };
    match cmd {
        Command::List => {
            let c = o.core();
            for r in c.library.list() {
                let on = if r.get("enabled") == Some(&Value::Bool(false)) { "off" } else { "on " };
                io.out(&format!("{on}\t{}\t{}", text(r.get("categoryId")), label(r)));
            }
            OK
        }
        Command::Presets => {
            for p in o.core().library.list_presets() {
                io.out(&text(p.get("name")));
            }
            OK
        }
        Command::Search(words) => {
            let words: Vec<String> = words.to_lowercase().split_whitespace().map(String::from).collect();
            let catalog = crate::owner_presets::catalog_index(o);
            let mut found: Vec<String> = catalog
                .all()
                .map(|m| format!("{}\t{}", text(m.get("categoryId")), label(m)))
                .filter(|l| {
                    let l = l.to_lowercase();
                    words.iter().all(|w| l.contains(w.as_str()))
                })
                .collect();
            found.sort();
            for l in &found {
                io.out(l);
            }
            if found.is_empty() {
                io.err("nothing in the catalog has those words");
                return FAILED;
            }
            OK
        }
        Command::Install(word) => match install(o, word) {
            Ok((what, errors)) => {
                io.out(&format!("installed: {what}"));
                finish(&errors)
            }
            Err(e) => {
                io.err(&e);
                FAILED
            }
        },
        Command::Switch(word, _) | Command::Remove(word) => {
            let hit = named(o.core().library.list().iter(), word).cloned();
            let done = hit.and_then(|m| {
                let id = m.get("id").cloned().unwrap_or(Value::Null);
                let verb = match cmd {
                    Command::Switch(_, on) => {
                        ask(o, "mods:setEnabled", &[id, json!(on)])?;
                        if *on { "switched on" } else { "switched off" }
                    }
                    _ => {
                        ask(o, "mods:remove", &[id])?;
                        "removed"
                    }
                };
                Ok(format!("{verb}: {}", label(&m)))
            });
            match done {
                Ok(line) => {
                    io.out(&line);
                    finish(&[])
                }
                Err(e) => {
                    io.err(&e);
                    FAILED
                }
            }
        }
        Command::DisableAll => {
            let (mut errors, mut changed, mut schema) = (Vec::new(), 0, false);
            {
                let mut c = o.core();
                let records: Vec<Value> = c.library.list().to_vec();
                for rec in records.iter().filter(|r| r.get("enabled") != Some(&Value::Bool(false))) {
                    let id = rec.get("id").cloned().unwrap_or(Value::Null);
                    let files = files_of(rec.get("files").unwrap_or(&Value::Null));
                    let crate::owner::Core { installer, library, .. } = &mut *c;
                    // the files and the record go together, or neither does (mods:setEnabled)
                    let done = FileTx::run(installer.journal_dir.as_deref(), installer.tx_log(), |tx| {
                        installer.set_enabled(&files, false, id.as_str())?;
                        library.set_enabled(&id, false, Some(tx)).map_err(|e| e.to_string())?;
                        Ok::<(), String>(())
                    });
                    match done {
                        Ok(()) => {
                            schema |= touches_schema(rec)
                                || rec.get("categoryId").and_then(Value::as_str) == Some("cosmetic");
                            changed += 1;
                        }
                        Err(e) => errors.push(format!("{}: {e}", text(rec.get("name")))),
                    }
                }
            }
            if schema {
                drop(o.refresh_schema_in_background());
            }
            io.out(&format!("switched off: {changed}"));
            finish(&errors)
        }
        Command::Apply(word) if !word.contains("://") => {
            let want = word.to_lowercase();
            let saved = o
                .core()
                .library
                .list_presets()
                .iter()
                .find(|p| text(p.get("name")).trim().to_lowercase() == want)
                .map(|p| (text(p.get("name")), p.get("id").cloned().unwrap_or(Value::Null)));
            let Some((name, id)) = saved else {
                io.err(&format!("no preset is named \"{word}\""));
                return FAILED;
            };
            match ask(o, "presets:apply", &[id]) {
                Ok(r) => applied(&name, &r),
                Err(e) => {
                    io.err(&e);
                    FAILED
                }
            }
        }
        Command::Apply(link) => {
            // the remote switch alone: there is no game watch here, as there was none under Electron
            let stop = {
                let c = o.core();
                let lang = crate::feature_gate::note_lang(&Value::Object(c.settings.all()));
                crate::feature_gate::gate(false, || c.remote.feature("install", lang))
            };
            if let Some(stop) = stop {
                io.err(&error_of(&stop).unwrap_or_default());
                return FAILED;
            }
            let parked = crate::presets_service::import_preset_link(&mut o.core().library, &json!(link));
            if let Some(e) = error_of(&parked) {
                io.err(&e);
                return FAILED;
            }
            let preset = parked.get("preset").cloned().unwrap_or(Value::Null);
            let r = crate::owner_presets::flow(o, &preset, false);
            if let Some(e) = error_of(&r) {
                io.err(first_line(&e));
                return FAILED;
            }
            applied(&text(preset.get("name")), &r)
        }
    }
}

/// A command line's command run start to end: a line it cannot read exits at once, anything else
/// starts the owner (the game folder put right first) and runs. A panic is a failure with its
/// message on stderr, as a thrown error was.
pub fn main(parsed: Parsed, opts: Options, io: Arc<dyn Io>) -> i32 {
    let cmd = match parsed {
        Parsed::Usage(why) => {
            io.err(&why);
            return USAGE;
        }
        Parsed::Run(cmd) => cmd,
    };
    let shell_io = io.clone();
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let o = Owner::start(opts, Arc::new(CliShell(shell_io)));
        o.diag(&format!("command line: {cmd:?}"));
        run(&o, &cmd, &*io)
    }));
    match res {
        Ok(code) => code,
        Err(p) => {
            let msg = p
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_else(|| "the command stopped".into());
            io.err(first_line(&msg));
            FAILED
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn argv(a: &[&str]) -> Vec<String> {
        ["dota2-mod-manager.exe", "--write-jail=sandbox", "--user-data-dir=x"]
            .iter()
            .chain(a)
            .map(|s| s.to_string())
            .collect()
    }

    #[test]
    fn a_command_line_names_one_command_and_an_ordinary_start_names_none() {
        assert_eq!(command(&argv(&[])), None);
        assert_eq!(command(&argv(&["d2mm://preset/abc"])), None, "a clicked link is the window's, not a command");
        assert_eq!(command(&argv(&["--list"])), Some(Parsed::Run(Command::List)));
        assert_eq!(command(&argv(&["--disable-all", "--headless"])), Some(Parsed::Run(Command::DisableAll)));
        assert_eq!(
            command(&argv(&["--apply", "d2mm://preset/abc"])),
            Some(Parsed::Run(Command::Apply("d2mm://preset/abc".into())))
        );
        assert_eq!(
            command(&argv(&["--apply=https://dota2modmanager.com/p/#abc"])),
            Some(Parsed::Run(Command::Apply("https://dota2modmanager.com/p/#abc".into())))
        );
    }

    #[test]
    fn a_command_line_it_cannot_run_says_why_with_the_usage() {
        for a in
            [&["--apply"][..], &["--apply", "--list"], &["--apply="], &["--list", "--disable-all"], &["--headless"]]
        {
            match command(&argv(a)) {
                Some(Parsed::Usage(why)) => assert!(why.contains("usage: --list"), "{a:?}: {why}"),
                other => panic!("{a:?}: {other:?}"),
            }
        }
        let Some(Parsed::Usage(why)) = command(&argv(&["--apply"])) else { unreachable!() };
        assert_eq!(why, format!("--apply needs a preset link or name. {USAGE_LINE}"));
    }

    #[test]
    fn a_command_with_a_word_takes_it_either_way() {
        let run = |a: &[&str]| match command(&argv(a)) {
            Some(Parsed::Run(c)) => c,
            other => panic!("{a:?}: {other:?}"),
        };
        assert_eq!(run(&["--install", "Clean HUD"]), Command::Install("Clean HUD".into()));
        assert_eq!(run(&["--enable=Juggernaut (Red)"]), Command::Switch("Juggernaut (Red)".into(), true));
        assert_eq!(run(&["--disable", "hud/Clean HUD", "--headless"]), Command::Switch("hud/Clean HUD".into(), false));
        assert_eq!(run(&["--install", "https://a.b/c?d=1"]), Command::Install("https://a.b/c?d=1".into()));
        assert!(matches!(command(&argv(&["--remove"])), Some(Parsed::Usage(w)) if w.starts_with("--remove needs a mod's name")));
    }

    #[derive(Default)]
    struct Lines(Mutex<(Vec<String>, Vec<String>)>);
    impl Io for Lines {
        fn out(&self, line: &str) {
            self.0.lock().unwrap().0.push(line.into());
        }
        fn err(&self, line: &str) {
            self.0.lock().unwrap().1.push(line.into());
        }
    }
    impl Lines {
        fn take(&self) -> (Vec<String>, Vec<String>) {
            std::mem::take(&mut *self.0.lock().unwrap())
        }
    }

    fn opts(ud: &std::path::Path) -> Options {
        Options {
            user_data: ud.to_path_buf(),
            app_version: "9.9.9".into(),
            app_root: ud.to_path_buf(),
            downloads: ud.to_path_buf(),
            uninstall: false,
            system_languages: None,
            find_game: Box::new(|| None),
            dota_running: Box::new(|| false),
            now: crate::net_fetch::now_ms,
        }
    }

    fn temp() -> std::path::PathBuf {
        let ud = std::env::temp_dir().join(format!("mm-cli-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&ud).unwrap();
        std::fs::write(ud.join("settings.json"), "{}").unwrap();
        ud
    }

    #[test]
    fn a_line_it_cannot_read_exits_64_before_anything_starts() {
        let io = Arc::new(Lines::default());
        let ud = std::env::temp_dir().join(format!("mm-cli-never-{}", uuid::Uuid::new_v4().simple()));
        assert_eq!(main(Parsed::Usage("why".into()), opts(&ud), io.clone()), USAGE);
        assert_eq!(io.take(), (vec![], vec!["why".to_string()]));
        assert!(!ud.exists(), "no owner was started, so nothing was written");
    }

    #[test]
    fn list_says_every_mod_and_disable_all_switches_them_off_and_keeps_them() {
        let ud = temp();
        {
            let mut lib = crate::library::Library::new(&ud);
            lib.add(&json!({ "categoryId": "heroes", "name": "Juggernaut", "styleLabel": "Red", "files": [] }), None)
                .unwrap();
            let off = lib.add(&json!({ "categoryId": "terrain", "name": "Desert", "files": [] }), None).unwrap();
            lib.set_enabled(&off["id"], false, None).unwrap();
            lib.add(&json!({ "categoryId": "hud", "name": "Clean HUD", "files": [] }), None).unwrap();
        }
        let io = Arc::new(Lines::default());
        assert_eq!(main(Parsed::Run(Command::List), opts(&ud), io.clone()), OK);
        let (out, err) = io.take();
        assert_eq!(out, ["on \theroes\tJuggernaut (Red)", "off\tterrain\tDesert", "on \thud\tClean HUD"]);
        assert!(err.is_empty(), "{err:?}");

        assert_eq!(main(Parsed::Run(Command::DisableAll), opts(&ud), io.clone()), OK);
        assert_eq!(io.take(), (vec!["switched off: 2".to_string()], vec![]));
        let lib = crate::library::Library::new(&ud);
        assert_eq!(lib.list().len(), 3, "kept in My mods");
        assert!(lib.list().iter().all(|r| r["enabled"] == json!(false)));

        // nothing left on: nothing to do, and still done
        assert_eq!(main(Parsed::Run(Command::DisableAll), opts(&ud), io.clone()), OK);
        assert_eq!(io.take().0, ["switched off: 0"]);
        let _ = std::fs::remove_dir_all(ud);
    }

    #[test]
    fn a_mod_is_switched_and_removed_by_the_name_the_list_gives() {
        let ud = temp();
        {
            let mut lib = crate::library::Library::new(&ud);
            for (cat, name, style) in
                [("heroes", "Juggernaut", json!("Red")), ("hud", "Clean", Value::Null), ("fonts", "Clean", Value::Null)]
            {
                lib.add(&json!({ "categoryId": cat, "name": name, "styleLabel": style, "files": [] }), None).unwrap();
            }
        }
        let io = Arc::new(Lines::default());
        let go = |c: Command| {
            let code = main(Parsed::Run(c), opts(&ud), io.clone());
            (code, io.take())
        };
        let said = |s: &str| (vec![s.to_string()], vec![]);
        assert_eq!(go(Command::Switch("juggernaut (red)".into(), false)), (OK, said("switched off: Juggernaut (Red)")));
        assert_eq!(crate::library::Library::new(&ud).list()[0]["enabled"], json!(false));
        let two = "\"Clean\" fits 2 mods: fonts/Clean, hud/Clean".to_string();
        assert_eq!(go(Command::Remove("Clean".into())), (FAILED, (vec![], vec![two])), "never a guess");
        assert_eq!(go(Command::Remove("hud/Clean".into())), (OK, said("removed: Clean")));
        assert_eq!(crate::library::Library::new(&ud).list().len(), 2);
        let none = "no mod is named \"Ghost\"".to_string();
        assert_eq!(go(Command::Switch("Ghost".into(), true)), (FAILED, (vec![], vec![none])));
        let _ = std::fs::remove_dir_all(ud);
    }

    #[test]
    fn a_link_it_cannot_read_fails_with_one_line_and_parks_nothing() {
        let ud = temp();
        let io = Arc::new(Lines::default());
        assert_eq!(main(Parsed::Run(Command::Apply("d2mm://preset/garbage".into())), opts(&ud), io.clone()), FAILED);
        let (out, err) = io.take();
        assert!(out.is_empty(), "{out:?}");
        assert_eq!(err.len(), 1, "{err:?}");
        assert!(crate::library::Library::new(&ud).list_presets().is_empty());
        let _ = std::fs::remove_dir_all(ud);
    }

    #[test]
    fn the_progress_bar_is_said_as_it_happens_and_a_window_is_refused() {
        let io = Arc::new(Lines::default());
        let shell = CliShell(io.clone());
        shell.event("progress", vec![json!({ "type": "stage", "label": "Juggernaut", "stage": "установка" })]);
        shell.event("progress", vec![json!({ "type": "download", "label": "Juggernaut", "done": 1 })]);
        shell.event("mod-link", vec![json!({ "type": "stage" })]);
        assert_eq!(io.take().0, ["Juggernaut: установка"]);
        assert!(shell.request("win.show", vec![]).is_ok());
        assert!(shell.request("dialog.open", vec![]).is_err());
    }
}
