//! Every ValveResourceFormat run goes through here: the game's icons, a mod's preview pictures,
//! the 3D of models and maps, the rank medals, hero paint's textures. One time-limit policy, one
//! retry over the two refusals that pass by themselves, and one error a person can act on.
//!
//! Six diagnostics reports in December 2026 (4AAZQH, 7DVST8, WZR9EK among them) showed the bare
//! failures this answers: exit -1073741502 (0xC0000142, a DLL that never initialised), "os error
//! 5" on the spawn (something else holds the file - an antivirus scanning the fresh download is
//! the usual holder), and an export killed by the flat one-minute limit while another export was
//! reading the same disk. The first two are the machine refusing a program that works; the third
//! is a limit that did not know how big the job was.

use std::path::Path;
use std::time::Duration;

use serde_json::json;

use crate::i18n::t;

/// The exit code Windows gives a process whose DLL failed to initialise: 0xC0000142
/// (STATUS_DLL_INIT_FAILED) as an i32. The tool never started, so this is never its opinion of
/// the export; low memory and an antivirus hooking the process are what usually produce it.
const DLL_INIT_FAILED: i32 = 0xC000_0142u32 as i32;

/// The waits before the second and the third attempt. An antivirus scan of the fifty-megabyte
/// exe is a matter of seconds, so a retry that comes at once is refused again; these do not.
const BACKOFF: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(3)];

/// The floor of a run's time limit: one icon or one model is seconds, and the tool's cold start
/// on a slow disk eats most of a minute by itself.
const BASE_MS: u64 = 60_000;

/// The ceiling: a run that takes longer than this is stuck, and a caller is waiting on it. The
/// whole map is the one export given it up front (the rule `tool_timeout_ms` had before this
/// module: at one minute it never finished for somebody on an HDD, ten times running).
const CAP_MS: u64 = 10 * 60_000;

/// What a megabyte of input and a file named by the filter are each worth of time, at the pace
/// of a slow disk on a busy machine: the reports show a map export and an icon cache reading the
/// game's archives side by side, four seconds for one sprite.
const MS_PER_MB: u64 = 1_000;
const MS_PER_FILE: u64 = 5_000;

/// How long this run may take. The limit grows with the size of the export as far as the
/// arguments tell it: the bytes of the `-i` input when it is a file on disk or a staged folder,
/// and the number of files the `-f` filter names. A vpk's own bytes are its index, not what the
/// run reads out of it, but they still grow with the game, and the filter's count is the rest.
pub fn timeout_ms(args: &[String]) -> u64 {
    if args.iter().any(|a| a.ends_with(".vwrld_c")) {
        return CAP_MS;
    }
    let mut ms = BASE_MS;
    if let Some(input) = after(args, "-i") {
        ms += (input_bytes(Path::new(input)) / (1024 * 1024)).saturating_mul(MS_PER_MB);
    }
    if let Some(filter) = after(args, "-f") {
        ms += filter.split(',').filter(|s| !s.is_empty()).count() as u64 * MS_PER_FILE;
    }
    ms.min(CAP_MS)
}

/// The value of the first `flag` among `args`.
fn after<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).map(String::as_str)
}

/// The bytes at `path`: a file's own length, a folder's files summed. The walk is bounded: a
/// staged folder is dozens of files, and the bound only keeps a path nobody meant off a scan of
/// the whole game.
fn input_bytes(path: &Path) -> u64 {
    if let Ok(m) = std::fs::metadata(path) {
        if m.is_file() {
            return m.len();
        }
    }
    let (mut total, mut seen) = (0u64, 0u32);
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if seen >= 20_000 {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            seen += 1;
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() {
                stack.push(e.path());
            } else {
                total += m.len();
            }
        }
    }
    total
}

/// A refusal worth another attempt: the spawn the OS answered with access denied (os error 5 -
/// a file held by something else), or the process that died initialising a DLL. A timeout is
/// not: a stuck export does not unstick on the second try, and trying again costs the limit
/// once more.
fn refused(detail: &str, code: Option<i32>) -> bool {
    code == Some(DLL_INIT_FAILED) || detail.contains("(os error 5)")
}

/// What the person is told when the tool would not even start, with the technical detail kept
/// for the log and the diagnostics report.
fn startup_error(detail: &str) -> String {
    t("ValveResourceFormat не запускается ({0}): скорее всего, его файл заблокировал антивирус или системе не хватило памяти. Добавь папку Dota 2 Mod Manager в исключения антивируса и перезапусти приложение; если не помогло, перезагрузи компьютер или удали инструмент в Настройках и скачай его заново.", &[json!(detail)])
}

/// One ValveResourceFormat run to its end: the exit code 0, or the error. A run the machine
/// refused ([`refused`]) is tried twice more after [`BACKOFF`]; still refused, the error is the
/// plain one ([`startup_error`]). A failure of the tool's own - a bad source, a file it could
/// not find in the archive - is answered as it said it, once.
pub fn run(exe: &str, args: &[String]) -> Result<(), String> {
    run_with_backoff(exe, args, &BACKOFF)
}

/// [`run`] with the waits named, so a test does not sit through the real ones.
fn run_with_backoff(exe: &str, args: &[String], backoff: &[Duration]) -> Result<(), String> {
    let limit = timeout_ms(args);
    let attempt = || match crate::run_process::run(exe, args, None, &[], limit) {
        Ok((0, _)) => Ok(()),
        Ok((code, out)) => Err((format!("{exe} exited {code}: {}", out.trim()), Some(code))),
        Err(e) => Err((e, None)),
    };
    let mut fail = attempt();
    for wait in backoff {
        let Err((detail, code)) = &fail else { return Ok(()) };
        if !refused(detail, *code) {
            break;
        }
        std::thread::sleep(*wait);
        fail = attempt();
    }
    match fail {
        Ok(()) => Ok(()),
        Err((detail, code)) if refused(&detail, code) => Err(startup_error(&detail)),
        Err((detail, _)) => Err(detail),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    /// The three failures the December 2026 reports showed bare, and the ones that must not be
    /// mistaken for them.
    #[test]
    fn the_refusals_that_pass_are_told_from_the_failures_that_stay() {
        assert_eq!(DLL_INIT_FAILED, -1073741502, "the report's exit code, read back");
        // 7DVST8: "...Source2Viewer-CLI.exe: Отказано в доступе. (os error 5)" on the spawn
        assert!(refused("C:\\x\\Source2Viewer-CLI.exe: Отказано в доступе. (os error 5)", None));
        assert!(refused("C:\\x\\Source2Viewer-CLI.exe: Access is denied. (os error 5)", None));
        // 4AAZQH: "...Source2Viewer-CLI.exe exited -1073741502: " with no output at all
        assert!(refused("C:\\x\\Source2Viewer-CLI.exe exited -1073741502: ", Some(DLL_INIT_FAILED)));
        // WZR9EK: the flat limit - a stuck run is not tried again
        assert!(!refused("C:\\x\\Source2Viewer-CLI.exe: timed out after 60 s", None));
        // AMUXHR, M8M75J, YWQHXD: the tool ran and refused the job itself
        assert!(!refused("C:\\x\\Source2Viewer-CLI.exe exited 1: Found \"\" from gameinfo.gi", Some(1)));
        // a code beside the real one, and a message that only starts like it
        assert!(!refused("exited -1073741502: ", Some(-1073741503)));
        assert!(!refused("program not found (os error 2)", None));
        assert!(!refused("something (os error 55)", None));
    }

    /// The map keeps the ceiling the flat rule gave it, and everything else grows with what the
    /// run reads: the input's bytes when they are on disk, the filter's files on top.
    #[test]
    fn the_limit_grows_with_the_size_of_the_export() {
        // the decor window's map: its .vwrld_c is inside the archive, nothing to weigh here
        assert_eq!(timeout_ms(&crate::map_scene::export_args("dota.vpk", "world.glb")), CAP_MS);
        // one model out of a pak that is not on disk: the floor and that file's share
        let one = timeout_ms(&args(&["-i", "no-such.vpk", "-o", "out", "-f", "models/heroes/axe/axe.vmdl_c"]));
        assert_eq!(one, BASE_MS + MS_PER_FILE);
        // a batch: every file named by the filter gets its share
        let batch = ["panorama/images/x.vtex_c"; 12].join(",");
        assert_eq!(timeout_ms(&args(&["-i", "no-such.vpk", "-f", &batch])), BASE_MS + 12 * MS_PER_FILE);
        // a thousand files or a mountain of bytes: still the ceiling, never past it
        let many = ["x.vtex_c"; 1000].join(",");
        assert_eq!(timeout_ms(&args(&["-f", &many])), CAP_MS);
    }

    /// An input that is on disk counts its own bytes, a staged folder its files' - the shape
    /// mod_preview and the loose exports hand over.
    #[test]
    fn the_bytes_of_the_input_on_disk_count() {
        let dir = std::env::temp_dir().join(format!("mm-vrf-timeout-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("staged")).unwrap();
        // a 3 MB file, written as a hole: the length is what the policy reads
        let file = dir.join("picture.vtex_c");
        {
            use std::io::Seek;
            let mut f = std::fs::File::create(&file).unwrap();
            f.seek(std::io::SeekFrom::Start(3 * 1024 * 1024 - 1)).unwrap();
            std::io::Write::write_all(&mut f, &[0]).unwrap();
        }
        assert_eq!(timeout_ms(&args(&["-i", &file.to_string_lossy(), "-d"])), BASE_MS + 3 * MS_PER_MB);
        // a folder: its files summed
        for n in 0..2 {
            let p = dir.join("staged").join(format!("{n}.vtex_c"));
            std::fs::File::create(&p).unwrap().set_len(1024 * 1024).unwrap();
        }
        let staged = timeout_ms(&args(&["-i", &dir.join("staged").to_string_lossy(), "--recursive"]));
        assert_eq!(staged, BASE_MS + 2 * MS_PER_MB);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What the person sees when the tool would not start: the advice, and the code that was
    /// behind it, kept for the report.
    #[test]
    fn the_plain_error_says_what_to_try_and_keeps_the_detail() {
        let detail = "C:\\x\\Source2Viewer-CLI.exe: Access is denied. (os error 5)";
        let msg = startup_error(detail);
        assert!(msg.contains("ValveResourceFormat"), "{msg}");
        assert!(msg.contains("antivirus"), "the likely holder is named: {msg}");
        assert!(msg.contains(detail), "the technical detail is kept: {msg}");
    }

    /// A spawn the OS refuses every time (a folder is not a program, and Windows answers with
    /// access denied) comes back as the plain error after every attempt, not as the bare code.
    #[cfg(windows)]
    #[test]
    fn a_start_the_os_refuses_is_answered_in_plain_words() {
        let e = run_with_backoff("C:\\Windows", &[], &[Duration::ZERO; 2]).unwrap_err();
        assert!(e.contains("ValveResourceFormat"), "{e}");
        assert!(e.contains("(os error 5)"), "the detail is kept: {e}");
    }

    /// The report's 0xC0000142, once, and the same run again clean: nothing is lost to it.
    #[cfg(windows)]
    #[test]
    fn an_export_that_dies_of_a_dll_init_failure_once_is_not_lost() {
        let dir = std::env::temp_dir().join(format!("mm-vrf-flaky-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bat = dir.join("flaky.cmd");
        // the first run dies with STATUS_DLL_INIT_FAILED as the reports showed; every run after
        // it, marked by the file it left, exits clean
        std::fs::write(
            &bat,
            "@echo off\r\nif exist \"%~dp0ran.txt\" exit /b 0\r\necho x> \"%~dp0ran.txt\"\r\nexit /b -1073741502\r\n",
        )
        .unwrap();
        let r = run_with_backoff(&bat.to_string_lossy(), &[], &[Duration::ZERO; 2]);
        assert!(r.is_ok(), "the retry saved the run: {r:?}");
        assert!(dir.join("ran.txt").exists(), "the first attempt ran and died");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
