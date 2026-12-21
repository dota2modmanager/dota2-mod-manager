//! resourcecompiler.exe: Valve's compiler from the Dota 2 Workshop Tools, run on sources the app
//! staged, for the compiled files an arcana base, a hero's paint or an ability's sounds are made of.
//!
//! The compiler is not ours to ship: it comes with the Workshop Tools, a free DLC of Dota's in
//! Steam. It is found in game/bin/win64 of the user's game, or in a file the user picked, or in
//! the copy kept for Linux (workshop_tools.rs), and on Linux it runs under Wine in a prefix of
//! the app's (wine.rs).
//!
//! A source under content/dota_addons/<addon>/ of the compiler's install is compiled into the same
//! path under game/dota_addons/<addon>/, with "-nop4 -f -i <source>" from the compiler's folder.
//! The addon is ours (d2mm_<id>), made for one compile and deleted after it. A compile is minutes:
//! the shell runs `compile` off the main thread and one at a time, since every compile writes the
//! install's asset list.

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use crate::i18n::t;
use crate::vpk::Entry;
use crate::wine::{ensure_prefix, prefix_ready, wine_env, wine_path, RunProcess};
use crate::workshop_tools::ToolsKeeper;

/// The compiler's file name, as the Workshop Tools install it.
pub const COMPILER: &str = "resourcecompiler.exe";
/// A hero model with its animations is minutes, not seconds.
const COMPILE_TIMEOUT_MS: u64 = 10 * 60 * 1000;

/// One run over a whole playlist ([`ResourceCompiler::compile_together`]'s -filelist) is not one
/// hero model: its budget grows with the files in it, the model's 10 min floor plus 30 s a file,
/// capped at an hour. Sized for one model, a big pack on a busy CPU passed it and was killed
/// mid-build, so the own music never applied.
fn filelist_timeout_ms(files: usize) -> u64 {
    const PER_FILE_MS: u64 = 30 * 1000;
    const CAP_MS: u64 = 60 * 60 * 1000;
    COMPILE_TIMEOUT_MS.saturating_add((files as u64).saturating_mul(PER_FILE_MS)).min(CAP_MS)
}

/// The check Settings runs: the empty model a persona's base puts at each of the hero's slots.
const EMPTY_MODEL: &str = "<!-- kv3 encoding:text:version{e21c7f3c-8a33-41c5-9977-a76d3a32aa0d} format:modeldoc41:version{12fc9d44-453a-4ae4-b4d9-7e2ac0bbd4e0} -->
{
\trootNode =
\t{
\t\t_class = \"RootNode\"
\t\tchildren = [  ]
\t\tmodel_archetype = \"\"
\t\tprimary_associated_entity = \"\"
\t\tanim_graph_name = \"\"
\t\tbase_model_name = \"\"
\t}
}
";
const CHECK_SOURCE: &str = "models/d2mm_check/empty.vmdl";

/// Where the Workshop Tools put the compiler in a game folder (dota 2 beta/game).
pub fn compiler_in(game: &Path) -> PathBuf {
    game.join("bin").join("win64").join(COMPILER)
}

fn base_lower(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// The install a compiler belongs to, the folder with game/ and content/ in it, or None when it is
/// not one: the compiler finds the game through its own place in game/bin/win64.
pub fn install_of(exe: Option<&Path>) -> Option<PathBuf> {
    let exe = exe.filter(|e| !e.as_os_str().is_empty())?;
    if base_lower(exe) != COMPILER {
        return None;
    }
    let abs = crate::safe_zip::resolve(exe);
    let win64 = abs.parent()?;
    let bin = win64.parent()?;
    if base_lower(win64) != "win64" || base_lower(bin) != "bin" {
        return None;
    }
    let game = bin.parent()?;
    (exe.exists() && game.join("dota").join("gameinfo.gi").exists()).then(|| game.parent().map(Path::to_path_buf))?
}

/// A path inside an addon, as the game spells it: forward slashes, nothing that climbs out.
pub fn safe_rel(rel: &str) -> bool {
    !rel.is_empty()
        && !Path::new(rel).is_absolute()
        && !rel.contains(['\\', ':', '\0'])
        && rel.split('/').all(|s| !s.is_empty() && s != "." && s != "..")
}

/// What a source compiles to: a sound to a .vsnd_c, a Panorama style, layout or script to .vcss_c,
/// .vxml_c or .vjs_c, anything else to its own name and _c.
pub fn compiled_of(rel: &str) -> String {
    let lower = rel.to_lowercase();
    for ext in [".wav", ".mp3"] {
        if lower.ends_with(ext) {
            return format!("{}.vsnd_c", &rel[..rel.len() - ext.len()]);
        }
    }
    if lower.starts_with("panorama/") {
        for (ext, to) in [("css", ".vcss_c"), ("xml", ".vxml_c"), ("js", ".vjs_c")] {
            if lower.ends_with(&format!(".{ext}")) && rel.len() > "panorama/".len() + ext.len() {
                return format!("{}{to}", &rel[..rel.len() - ext.len() - 1]);
            }
        }
    }
    format!("{rel}_c")
}

/// A source file to stage, at its path in the addon.
pub struct SourceFile {
    pub path: String,
    pub data: Vec<u8>,
}

/// One compile: the addon's sources, and which of them to hand the compiler.
pub struct CompileJob {
    pub id: String,
    pub files: Vec<SourceFile>,
    pub compile: Vec<String>,
}

/// The last lines of what the compiler said, for an error a person can send along.
fn tail(out: &str, n: usize) -> String {
    let lines: Vec<&str> =
        crate::js::trim(out).split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).filter(|l| !l.is_empty()).collect();
    lines[lines.len().saturating_sub(n)..].join(" | ")
}

/// The exit code Windows gives a process that died of an access violation: 0xC0000005 as i32.
const ACCESS_VIOLATION: i32 = 0xC000_0005u32 as i32;

/// Whether the compiler died itself instead of refusing the sources: the access-violation exit
/// code, or the crash banner it prints ("Encountered accessviolation.", "Wrote minidump to ...").
/// The "Creating render device" line every run starts with does not count on its own.
fn crashed(code: i32, said: &str) -> bool {
    if code == ACCESS_VIOLATION {
        return true;
    }
    if code == 0 {
        return false;
    }
    let lower = said.to_lowercase();
    lower.contains("accessviolation")
        || lower.contains("access violation")
        || lower.contains("minidump")
        || lower.contains(".mdmp")
}

/// The dump the compiler names in "Wrote minidump to <path>", as it printed it; else any .mdmp
/// file its output mentions.
fn minidump_path(said: &str) -> Option<String> {
    const MARK: &str = "minidump to ";
    for line in said.lines() {
        if let Some(at) = line.to_lowercase().find(MARK) {
            let path = line[at + MARK.len()..].trim();
            if !path.is_empty() {
                return Some(path.to_string());
            }
        }
    }
    said.split_whitespace().find(|w| w.to_lowercase().ends_with(".mdmp")).map(|w| w.trim_matches('"').to_string())
}

/// What the person is told when Valve's compiler crashed: what it is and what to try. The dump,
/// when the compiler named one, is resolved against the folder it ran in, where it was written.
fn crash_error(said: &str, dir: Option<&Path>) -> String {
    let mut msg = t("resourcecompiler.exe упал с нарушением доступа (access violation): это сбой самого инструмента Valve, а не твоего мода. Обнови драйвер видеокарты, проверь целостность файлов Dota 2 в Steam (свойства Dota 2, «Установленные файлы»), и если не помогло, переустанови Dota 2 Workshop Tools в «Доп. контенте».", &[]);
    if let Some(dump) = minidump_path(said) {
        let full = match dir.filter(|_| Path::new(&dump).is_relative()) {
            Some(d) => d.join(&dump).display().to_string(),
            None => dump,
        };
        msg.push(' ');
        msg.push_str(&t("Минидамп: {0}", &[json!(full)]));
    }
    msg
}

fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
    let Ok(rd) = crate::js::read_dir(dir) else { return };
    for e in rd {
        let p = e.path();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            walk(&p, base, out);
        } else if let Ok(rel) = p.strip_prefix(base) {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

/// Where the compiler that runs comes from: picked in Settings, the game's own, or the kept copy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Source {
    Chosen,
    Game,
    Kept,
}

impl Source {
    fn name(self) -> &'static str {
        match self {
            Source::Chosen => "chosen",
            Source::Game => "game",
            Source::Kept => "kept",
        }
    }
}

/// The compiler as the app runs it: where it is, what it needs, and a compile.
pub struct ResourceCompiler {
    pub user_data: PathBuf,
    /// the game folder in Settings (dota 2 beta/game)
    pub game: Option<PathBuf>,
    /// the compiler the user picked in Settings
    pub chosen: Option<PathBuf>,
    /// whether it runs through Wine (off Windows)
    pub needs_wine: bool,
    /// the Wine found here (wine.rs find_wine), when it needs one
    pub wine: Option<PathBuf>,
    /// Valve's compiler first, the app's own only where Valve's is not installed (Settings, for
    /// when a Dota update breaks something the app's own writes); else the app's own first
    pub valve_first: bool,
}

fn io(e: std::io::Error) -> String {
    e.to_string()
}

impl ResourceCompiler {
    pub fn new(user_data: &Path, game: Option<PathBuf>, chosen: Option<PathBuf>) -> Self {
        ResourceCompiler {
            user_data: user_data.to_path_buf(),
            game,
            chosen,
            needs_wine: !cfg!(windows),
            wine: None,
            valve_first: false,
        }
    }

    pub fn prefix(&self) -> PathBuf {
        self.user_data.join("wine")
    }

    fn check_file(&self) -> PathBuf {
        self.user_data.join("compiler-check.json")
    }

    /// A check counts for the compiler it ran on, as that file was, and for the game it compiled
    /// against: another one picked, a new resourcecompiler.exe, or a Dota patch is unchecked again.
    fn stamp_of(&self, exe: &Path) -> Option<String> {
        std::fs::metadata(exe).ok()?;
        let ms = crate::terrain_age::mtime_ms(exe)?;
        let version = self.game.as_deref().and_then(crate::patch_watch::client_version).unwrap_or_default();
        Some(format!("{}|{}|{version}", exe.display(), crate::js::number(ms)))
    }

    fn last_check(&self, exe: Option<&Path>) -> Value {
        let Some(exe) = exe else { return Value::Null };
        let Some(Value::Object(mut check)) =
            std::fs::read_to_string(self.check_file()).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok())
        else {
            return Value::Null;
        };
        let stamp = check.shift_remove("stamp");
        if stamp.as_ref().and_then(Value::as_str) == self.stamp_of(exe).as_deref() && stamp.is_some() {
            Value::Object(check)
        } else {
            Value::Null
        }
    }

    /// The compiler that runs: the one picked, when it is one, else the game's own, else the copy.
    pub fn locate(
        &self,
        keeper: Option<&ToolsKeeper>,
        log: &mut dyn FnMut(String),
    ) -> Option<(PathBuf, PathBuf, Source)> {
        if let Some(picked) = &self.chosen {
            if let Some(install) = install_of(Some(picked)) {
                return Some((picked.clone(), install, Source::Chosen));
            }
        }
        if let Some(game) = &self.game {
            let own = compiler_in(game);
            if let Some(install) = install_of(Some(&own)) {
                return Some((own, install, Source::Game));
            }
        }
        keeper.and_then(|k| k.usable(log)).map(|(exe, install)| (exe, install, Source::Kept))
    }

    /// What Settings shows of the compiler.
    pub fn state(&self, keeper: Option<&ToolsKeeper>, log: &mut dyn FnMut(String)) -> Value {
        let found = self.locate(keeper, log);
        let wine = if self.needs_wine { self.wine.clone() } else { None };
        let made = self.needs_wine && prefix_ready(&self.prefix());
        let exe = found.as_ref().map(|f| f.0.clone());
        json!({
            "exe": exe.as_ref().map(|e| e.to_string_lossy().into_owned()),
            "chosen": found.as_ref().is_some_and(|f| f.2 == Source::Chosen),
            "source": found.as_ref().map(|f| f.2.name()),
            "kept": keeper.and_then(|k| k.info()).map(|k| json!({
                "from": k.from, "stamp": k.stamp, "bytes": crate::js::json_number(k.bytes),
                "at": crate::js::json_number(k.at), "layout": crate::js::json_number(k.layout),
            })),
            "keepable": keeper.is_some_and(|k| k.keepable()),
            "keptOutdated": keeper.is_some_and(|k| k.outdated()),
            "needsWine": self.needs_wine,
            "wine": wine.as_ref().map(|w| w.to_string_lossy().into_owned()),
            "prefixReady": made,
            "ready": found.is_some() && (!self.needs_wine || (wine.is_some() && made)),
            "check": self.last_check(exe.as_deref()),
            "valveFirst": self.valve_first,
        })
    }

    /// Everything a compile needs before it starts: the compiler, and off Windows Wine with its prefix.
    pub fn prepare(
        &self,
        keeper: Option<&ToolsKeeper>,
        run: RunProcess,
        log: &mut dyn FnMut(String),
    ) -> Result<(PathBuf, PathBuf, Option<PathBuf>), String> {
        let (exe, install, _) = self.locate(keeper, log).ok_or_else(need_workshop_tools)?;
        if !self.needs_wine {
            return Ok((exe, install, None));
        }
        let wine = self.wine.clone().ok_or_else(|| {
            t("Для resourcecompiler.exe нужен Wine: поставь его из пакетов своей системы или Proton в Steam", &[])
        })?;
        ensure_prefix(&self.prefix(), &wine.to_string_lossy(), run, log)?;
        Ok((exe, install, Some(wine)))
    }

    /// Compile a job: the files it made, at their paths. The caller runs one at a time.
    pub fn compile(
        &self,
        job: &CompileJob,
        keeper: Option<&ToolsKeeper>,
        run: RunProcess,
        log: &mut dyn FnMut(String),
    ) -> Result<Vec<Entry>, String> {
        self.compile_as(job, keeper, run, log, false)
    }

    /// [`Self::compile`] with every file of the job in one run of the compiler (its -filelist):
    /// the tools load once instead of once a file, which is most of the time a run takes. For a
    /// job of many files that do not lean on each other, the music's songs and events.
    pub fn compile_together(
        &self,
        job: &CompileJob,
        keeper: Option<&ToolsKeeper>,
        run: RunProcess,
        log: &mut dyn FnMut(String),
    ) -> Result<Vec<Entry>, String> {
        self.compile_as(job, keeper, run, log, true)
    }

    fn compile_as(
        &self,
        job: &CompileJob,
        keeper: Option<&ToolsKeeper>,
        run: RunProcess,
        log: &mut dyn FnMut(String),
        together: bool,
    ) -> Result<Vec<Entry>, String> {
        let addon_ok = (1..=64).contains(&job.id.len())
            && job.id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_');
        if !addon_ok {
            return Err(format!("not an addon name: {}", job.id));
        }
        if let Some(f) = job.files.iter().find(|f| !safe_rel(&f.path)) {
            return Err(format!("not a path inside an addon: {}", f.path));
        }
        if let Some(c) = job.compile.iter().find(|c| !job.files.iter().any(|f| &f.path == *c)) {
            return Err(format!("{c} is to be compiled and is not among the sources"));
        }
        // the app's own compiler first: no Workshop Tools, no Wine, no scratch addon in the game
        // a source it cannot read goes to Valve's where the Workshop Tools are installed; without
        // them the person is told what ours found wrong
        if crate::own_compiler::knows(job) && (!self.valve_first || self.locate(keeper, log).is_none()) {
            match crate::own_compiler::compile(job, log) {
                Ok(made) => return Ok(made),
                Err(e) if self.locate(keeper, log).is_none() => return Err(e),
                Err(e) => log(format!("own compiler: {} left to Valve's: {e}", job.id)),
            }
        }
        // one compile at a time in the whole app: each writes the install's asset list and an addon
        // of its job's name, and the channels now run their compiles with the core's lock let go
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let (exe, install, wine) = self.prepare(keeper, &mut *run, log)?;
        log(format!("resourcecompiler: {} with {}", job.id, exe.display()));
        let addon = format!("d2mm_{}", job.id);
        let content = install.join("content").join("dota_addons").join(&addon);
        let out = install.join("game").join("dota_addons").join(&addon);
        let clean = || {
            for d in [&content, &out] {
                let _ = std::fs::remove_dir_all(d);
            }
        };
        clean();
        let made = (|| -> Result<Vec<Entry>, String> {
            for f in &job.files {
                let to = content.join(&f.path);
                std::fs::create_dir_all(to.parent().unwrap_or(&content)).map_err(io)?;
                std::fs::write(&to, &f.data).map_err(io)?;
            }
            let cwd = exe.parent().map(Path::to_path_buf);
            let in_tool = |p: &Path| match &wine {
                Some(_) => wine_path(p),
                None => p.to_string_lossy().into_owned(),
            };
            // one run over a list of every source, named after the first; or a run a source
            let together_run = together && job.compile.len() > 1;
            let runs: Vec<(String, Vec<String>)> = if together_run {
                let list = content.join("d2mm_files.txt");
                let lines: Vec<String> = job.compile.iter().map(|rel| in_tool(&content.join(rel))).collect();
                std::fs::write(&list, lines.join("\r\n")).map_err(io)?;
                vec![(job.compile[0].clone(), vec!["-nop4".into(), "-f".into(), "-filelist".into(), in_tool(&list)])]
            } else {
                job.compile
                    .iter()
                    .map(|rel| {
                        (rel.clone(), vec!["-nop4".into(), "-f".into(), "-i".into(), in_tool(&content.join(rel))])
                    })
                    .collect()
            };
            // the single run over a whole playlist gets a budget that grows with it; a run a source
            // keeps the one model's budget
            let timeout = if together_run { filelist_timeout_ms(job.compile.len()) } else { COMPILE_TIMEOUT_MS };
            for (rel, args) in &runs {
                let started = std::time::Instant::now();
                let (code, said) = match &wine {
                    Some(w) => {
                        let mut all = vec![exe.to_string_lossy().into_owned()];
                        all.extend(args.iter().cloned());
                        run(&w.to_string_lossy(), &all, cwd.as_deref(), &wine_env(&self.prefix()), timeout)?
                    }
                    None => run(&exe.to_string_lossy(), args, cwd.as_deref(), &[], timeout)?,
                };
                log(format!(
                    "resourcecompiler: {rel} exited with {code} after {} s",
                    crate::js::to_fixed(started.elapsed().as_secs_f64(), 1)
                ));
                // the tools' own libraries of two Dota updates: it refuses whatever the file
                if code != 0 && said.to_lowercase().contains("schema mismatches reported") {
                    return Err(t("Workshop Tools в игре от разных обновлений, и resourcecompiler.exe отказывается собирать. В Steam открой свойства Dota 2, «Установленные файлы», и проверь целостность файлов. Если не помогло, Valve ещё не обновили Workshop Tools под этот патч: подожди их обновления", &[]));
                }
                // the compiler died itself (an access violation while it creates the render
                // device), not refused the sources: the raw tail would only frighten, so it goes
                // to the log and the person gets what to try
                if crashed(code, &said) {
                    log(format!("resourcecompiler: {rel} crashed, its output:\n{said}"));
                    return Err(crash_error(&said, cwd.as_deref()));
                }
                // in one run over a list, the source whose file did not come out is the one to name
                let missing =
                    if together { job.compile.iter().find(|r| !out.join(compiled_of(r)).exists()) } else { None };
                let rel = missing.unwrap_or(rel);
                if code != 0 || !out.join(compiled_of(rel)).exists() {
                    let why = Some(tail(&said, 8)).filter(|s| !s.is_empty()).unwrap_or_else(|| format!("exit {code}"));
                    return Err(t("resourcecompiler.exe не собрал {0}: {1}", &[json!(rel), json!(why)]));
                }
            }
            // the compiled files, and not the tools' own notes about the addon beside them
            let mut rels = Vec::new();
            walk(&out, &out, &mut rels);
            rels.into_iter()
                .filter(|r| r.ends_with("_c") && !r.starts_with("tools_"))
                .map(|r| std::fs::read(out.join(&r)).map(|d| crate::vpk::entry_at(&r, d.into())).map_err(io))
                .collect()
        })();
        clean();
        made
    }

    /// Compile the empty model and keep how it went: whether this compiler, here, compiles at all.
    pub fn check(
        &self,
        keeper: Option<&ToolsKeeper>,
        run: RunProcess,
        on_step: &mut dyn FnMut(&str),
        log: &mut dyn FnMut(String),
    ) -> Value {
        let started = std::time::Instant::now();
        let tried = (|| -> Result<(), String> {
            if self.needs_wine {
                on_step("wine");
                self.prepare(keeper, &mut *run, log)?;
            }
            on_step("compile");
            let job = CompileJob {
                id: "check".into(),
                files: vec![SourceFile { path: CHECK_SOURCE.into(), data: EMPTY_MODEL.as_bytes().to_vec() }],
                compile: vec![CHECK_SOURCE.into()],
            };
            self.compile(&job, keeper, &mut *run, log).map(|_| ())
        })();
        let seconds = started.elapsed().as_secs_f64();
        let mut result = Map::new();
        result.insert("ok".into(), json!(tried.is_ok()));
        if let Err(e) = &tried {
            result.insert("message".into(), json!(e));
        }
        result.insert("seconds".into(), crate::js::json_number(seconds));
        result.insert("at".into(), crate::js::json_number(crate::library::now()));
        let exe = self.locate(keeper, log).map(|f| f.0);
        if let Some(stamp) = exe.as_deref().and_then(|e| self.stamp_of(e)) {
            let mut kept = result.clone();
            kept.insert("stamp".into(), json!(stamp));
            if std::fs::create_dir_all(&self.user_data).is_ok() {
                let _ = std::fs::write(self.check_file(), Value::Object(kept).to_string());
            }
        }
        let how = match &tried {
            Ok(()) => "passed".to_string(),
            Err(e) => format!("failed: {e}"),
        };
        log(format!("resourcecompiler: check {how} in {} s", crate::js::to_fixed(seconds, 1)));
        Value::Object(result)
    }
}

/// What the player is told when Valve's compiler is not there, wherever a build needs it.
pub fn need_workshop_tools() -> String {
    t("Нужны Dota 2 Workshop Tools, бесплатное дополнение в Steam. Открой свойства Dota 2, вкладку «Доп. контент», отметь Dota 2 Workshop Tools и дождись загрузки", &[])
}

#[cfg(test)]
mod filelist_timeout_tests {
    use super::{filelist_timeout_ms, COMPILE_TIMEOUT_MS};

    #[test]
    fn the_playlist_budget_grows_with_the_files_and_stops_at_an_hour() {
        // the floor is the one model's budget, and each file adds 30 s on top of it
        assert_eq!(filelist_timeout_ms(0), COMPILE_TIMEOUT_MS);
        assert_eq!(filelist_timeout_ms(2), COMPILE_TIMEOUT_MS + 60_000);
        assert_eq!(filelist_timeout_ms(60), COMPILE_TIMEOUT_MS + 60 * 30_000);
        // a big pack (60 songs + 40 events) reaches the cap; past it the budget stays there
        assert_eq!(filelist_timeout_ms(100), 60 * 60 * 1000);
        assert_eq!(filelist_timeout_ms(500), 60 * 60 * 1000);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What resourcecompiler.exe printed for kaka makaka (Discord support, 2026-12-07), verbatim:
    /// a GTX 1050 Ti on driver 32.0.15.8278, the crash banner and the dump it wrote.
    const CRASH_OUTPUT: &str = "Creating render device for graphics adapter 0 'NVIDIA GeForce GTX 1050 Ti' [VendorId 0x10DE / DeviceId 0x1C82]:\n32.0.15.8278\n\n\n---------------------------------------------------------\nEncountered accessviolation.\nWrote minidump to .\\resourcecompiler_2026_1207_235556_0_accessviolation.mdmp\n---------------------------------------------------------\n";
    const DUMP: &str = ".\\resourcecompiler_2026_1207_235556_0_accessviolation.mdmp";

    #[test]
    fn the_discord_crash_classifies_by_banner_and_by_exit_code() {
        assert_eq!(ACCESS_VIOLATION, -1073741819);
        assert!(crashed(1, CRASH_OUTPUT), "the banner is a crash whatever exit code came with it");
        assert!(crashed(ACCESS_VIOLATION, ""), "the access-violation exit code is a crash with no output");
        assert!(crashed(ACCESS_VIOLATION, CRASH_OUTPUT));
    }

    #[test]
    fn an_ordinary_refusal_is_not_a_crash() {
        // the render-device line starts every run, even one that only refuses a source
        let said = "Creating render device for graphics adapter 0 'NVIDIA GeForce GTX 1050 Ti':\nmodels/bad.vmdl: error: unknown node class\n";
        assert!(!crashed(1, said));
        assert!(!crashed(1, "schema mismatches reported"));
        assert!(!crashed(0, CRASH_OUTPUT), "a run that exited 0 did not crash");
    }

    #[test]
    fn the_minidump_is_the_path_the_compiler_named() {
        assert_eq!(minidump_path(CRASH_OUTPUT).as_deref(), Some(DUMP));
        assert_eq!(minidump_path("Wrote minidump to C:\\dumps\\x.mdmp").as_deref(), Some("C:\\dumps\\x.mdmp"));
        assert_eq!(minidump_path("nothing about a dump"), None);
    }

    #[test]
    fn the_crash_error_says_what_to_try_and_names_the_dump() {
        let msg = crash_error(CRASH_OUTPUT, None);
        assert!(msg.contains("access violation"));
        assert!(msg.contains("driver"), "the advice to update the graphics driver");
        assert!(msg.contains("Workshop Tools"));
        assert!(msg.contains(DUMP));
        assert!(!msg.contains("-----"), "the raw banner stays in the log, not in the error");
        // a relative dump is resolved against the compiler's folder, where it was written
        let dir = Path::new("C:/game/bin/win64");
        let msg = crash_error(CRASH_OUTPUT, Some(dir));
        assert!(msg.contains(&dir.join(DUMP).display().to_string()));
    }

    /// A compiler file in a throwaway install, the shape locate() accepts.
    fn crash_tree(tag: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("mm-rc-{tag}-{}", uuid::Uuid::new_v4().simple()));
        let win64 = dir.join("game").join("bin").join("win64");
        std::fs::create_dir_all(&win64).unwrap();
        std::fs::create_dir_all(dir.join("game").join("dota")).unwrap();
        std::fs::write(dir.join("game").join("dota").join("gameinfo.gi"), "").unwrap();
        let exe = win64.join(COMPILER);
        std::fs::write(&exe, "").unwrap();
        (dir, exe)
    }

    fn job() -> CompileJob {
        CompileJob {
            id: "crash".into(),
            files: vec![SourceFile { path: "models/x.vmdl".into(), data: b"{}".to_vec() }],
            compile: vec!["models/x.vmdl".into()],
        }
    }

    #[test]
    fn a_crashed_compile_returns_the_hint_and_logs_the_raw_output() {
        let (dir, exe) = crash_tree("crash");
        let rc =
            ResourceCompiler { user_data: dir.clone(), game: None, chosen: Some(exe), needs_wine: false, wine: None, valve_first: false };
        let mut run = |_: &str,
                       _: &[String],
                       _: Option<&Path>,
                       _: &[(String, String)],
                       _: u64|
         -> Result<(i32, String), String> { Ok((ACCESS_VIOLATION, CRASH_OUTPUT.to_string())) };
        let mut lines = Vec::new();
        let mut log = |s: String| lines.push(s);
        let err = rc.compile(&job(), None, &mut run, &mut log).unwrap_err();
        assert!(err.contains("resourcecompiler_2026_1207_235556_0_accessviolation.mdmp"), "the dump is named");
        assert!(!err.contains("-----"), "not the raw tail of the output");
        assert!(lines.iter().any(|l| l.contains("Encountered accessviolation.")), "the raw output is kept in the log");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_ordinary_failure_keeps_the_tail_in_the_error() {
        let (dir, exe) = crash_tree("refusal");
        let rc =
            ResourceCompiler { user_data: dir.clone(), game: None, chosen: Some(exe), needs_wine: false, wine: None, valve_first: false };
        let mut run = |_: &str,
                       _: &[String],
                       _: Option<&Path>,
                       _: &[(String, String)],
                       _: u64|
         -> Result<(i32, String), String> {
            Ok((1, "models/x.vmdl: error: unknown node class".to_string()))
        };
        let mut log = |_: String| {};
        let err = rc.compile(&job(), None, &mut run, &mut log).unwrap_err();
        assert!(err.contains("models/x.vmdl"), "the source is named");
        assert!(err.contains("unknown node class"), "the tail is kept");
        assert!(!err.contains("Minidump"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
