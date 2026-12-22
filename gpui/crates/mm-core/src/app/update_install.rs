//! Putting a fetched version in the place of the running one.
//!
//! What each kind of copy does is electron-updater's, which the released 5.x copies use: Windows
//! runs the release's Setup.exe (gpui/installer/windows), an AppImage replaces its own file, a
//! .deb and an .rpm go through the system's package manager as root. A Mac bundle and a portable
//! copy install nothing, and a build out of a checkout does not look at all.
//!
//! The commands are made by functions that touch nothing, so each system's are tested on any.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{ErrorKind, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use sha2::{Digest, Sha512};

use crate::update_feed::Os;
use crate::update_fetch::Ready;
use crate::update_http::{sha512_of, while_held};
use crate::updater::How;

/// How this copy gets a new version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Way {
    /// Windows, installed: the release's Setup.exe
    Nsis,
    /// the AppImage's own file, the one $APPIMAGE names
    AppImage(PathBuf),
    /// a system package; the program to start again, which the running process can no longer name
    /// once its file is replaced
    Deb(PathBuf),
    Rpm(PathBuf),
    /// told of a version and sent to the release page (macOS)
    Manual,
    /// told of a version, which is put beside it (portable_update.rs)
    Portable,
    /// never looks; why, for the log
    Never(&'static str),
}

impl Way {
    pub fn looks(&self) -> bool {
        !matches!(self, Way::Never(_))
    }

    /// The release's file this copy installs from, None when it installs nothing.
    pub fn extension(&self) -> Option<&'static str> {
        match self {
            Way::Nsis => Some("exe"),
            Way::AppImage(_) => Some("AppImage"),
            Way::Deb(_) => Some("deb"),
            Way::Rpm(_) => Some("rpm"),
            Way::Manual | Way::Portable | Way::Never(_) => None,
        }
    }

    /// `InstallFacts::silent_install`. An AppImage asks nothing either, and is replaced as the
    /// person quits, as 5.x did it; it is not started again hidden, because a Linux desktop without a
    /// tray would leave it running with nothing on screen. A package asks for a password.
    pub fn silent(&self, quitting: bool) -> bool {
        match self {
            Way::Nsis => true,
            Way::AppImage(_) => quitting,
            _ => false,
        }
    }
}

/// What [`way_of`] decides from.
#[derive(Debug, Clone, Default)]
pub struct CopyFacts {
    pub exe: PathBuf,
    /// built without --release
    pub debug: bool,
    /// lies where cargo put it
    pub in_target: bool,
    /// held to a sandbox (write_jail.rs)
    pub jailed: bool,
    /// Windows: no uninstaller beside it (portable_update.rs)
    pub portable: bool,
    /// $APPIMAGE and $APPDIR
    pub appimage: Option<PathBuf>,
    pub appdir: Option<PathBuf>,
    /// resources/package-type beside the program, as gpui/tools/package-linux.mjs writes it
    pub package: Option<String>,
}

pub fn way_of(os: Os, f: &CopyFacts) -> Way {
    if f.jailed {
        return Way::Never("held to a sandbox");
    }
    // its folder has no uninstaller either, so without this it would pass for a portable copy
    if f.debug || f.in_target {
        return Way::Never("a development build");
    }
    match os {
        Os::Windows if f.portable => Way::Portable,
        Os::Windows => Way::Nsis,
        Os::Mac if f.exe.parent().is_some_and(|d| d.ends_with("Contents/MacOS")) => Way::Manual,
        Os::Mac => Way::Never("not an application bundle"),
        Os::Linux => match (f.package.as_deref().map(str::trim), &f.appimage, &f.appdir) {
            // first: started from another program's AppImage, a package inherits its $APPIMAGE
            (Some("deb"), ..) => Way::Deb(f.exe.clone()),
            (Some("rpm"), ..) => Way::Rpm(f.exe.clone()),
            (Some(_), ..) => Way::Never("a package of a kind the project does not release"),
            (None, Some(file), Some(dir)) if f.exe.starts_with(dir) => Way::AppImage(file.clone()),
            _ => Way::Never("neither an AppImage nor a package of the project's"),
        },
    }
}

/// A checkout's build, wherever it is asked (the app's place.rs too): under a `target` folder, or
/// among what cargo leaves beside a program, for a target folder named otherwise (CARGO_TARGET_DIR).
pub fn built_by_cargo(exe: &Path) -> bool {
    let left = |name: &str| exe.with_file_name(name).exists();
    exe.components().any(|c| c.as_os_str() == "target")
        || exe.with_extension("d").is_file()
        || left(".fingerprint")
        || left(".cargo-lock")
}

/// The running copy's way. Asked once at start: after an install the answer is no longer there.
pub fn this_copy() -> Way {
    let Ok(exe) = std::env::current_exe() else { return Way::Never("its own file is not known") };
    let dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    let named = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    way_of(
        Os::here(),
        &CopyFacts {
            debug: cfg!(debug_assertions),
            in_target: built_by_cargo(&exe),
            jailed: !crate::write_jail::roots().is_empty(),
            portable: crate::portable_update::portable_dir_of(&exe, cfg!(windows)).is_some(),
            appimage: named("APPIMAGE").filter(|p| p.is_absolute()),
            appdir: named("APPDIR"),
            package: std::fs::read_to_string(dir.join("resources").join("package-type")).ok(),
            exe,
        },
    )
}

/// Who asked for the install, and what comes after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// the window's button: the new version opens
    Button,
    /// the person quit: nothing opens
    Quit,
    /// nobody is looking: it starts again in the tray
    Hidden,
}

impl std::convert::From<How> for When {
    fn from(how: How) -> When {
        match how {
            How::RestartHidden => When::Hidden,
            How::NoRestart => When::Quit,
        }
    }
}

/// Why a fetched version did not go in. The old one is still there after every one of these.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InstallError {
    #[error("no update has been fetched")]
    Nothing,
    #[error("the update is being installed already")]
    Already,
    /// it is fetched again at the next look
    #[error("the fetched update is not the file the release published")]
    Damaged,
    #[error("the folder {} cannot be written to; move the program to a folder of your own", .0.display())]
    ReadOnly(PathBuf),
    #[error("the system was not given permission to install the update")]
    NotAllowed,
    #[error("no package manager was found to install the update with")]
    NoPackageManager,
    #[error("the update did not install: {0}")]
    Failed(String),
}

/// How a command ended: its exit code and what it said, or why it never ran.
pub type Ended = Result<(Option<i32>, String), String>;

/// A program and its arguments, each handed over as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cmd {
    pub program: PathBuf,
    pub args: Vec<OsString>,
}

impl Cmd {
    fn new<A: Into<OsString>>(program: impl Into<PathBuf>, args: impl IntoIterator<Item = A>) -> Cmd {
        Cmd { program: program.into(), args: args.into_iter().map(Into::into).collect() }
    }

    fn command(&self) -> Command {
        let mut c = Command::new(&self.program);
        c.args(&self.args).stdin(Stdio::null());
        // the person's own environment, not the one the AppImage made for its libraries
        crate::host_env::apply(&mut c);
        c
    }

    /// Start it and let it go: it outlives this program.
    pub fn start(&self) -> Result<(), String> {
        let mut c = self.command();
        // its folder may be the one being replaced
        c.stdout(Stdio::null()).stderr(Stdio::null()).current_dir(std::env::temp_dir());
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut c, 0);
        c.spawn().map(|_| ()).map_err(|e| format!("{}: {e}", self.program.display()))
    }

    /// Run it to its end: the exit code, and the last of what it said against it.
    fn run(&self) -> Ended {
        let mut c = self.command();
        c.env("PATH", absolute_only(&std::env::var_os("PATH").unwrap_or_default()));
        let out = c.output().map_err(|e| format!("{}: {e}", self.program.display()))?;
        let said = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let from = said.char_indices().rev().nth(400).map_or(0, |(i, _)| i);
        Ok((out.status.code(), said[from..].to_string()))
    }
}

/// Setup.exe as electron-updater starts it (gpui/installer/windows/README.md has the flags).
/// `--background` is what the app is started with in the tray (tray.rs); an installer that does not
/// know it opens the window instead.
pub fn nsis_command(setup: &Path, when: When) -> Cmd {
    let args: &[&str] = match when {
        When::Button => &["--updated", "/S", "--force-run"],
        When::Quit => &["--updated", "/S"],
        When::Hidden => &["--updated", "/S", "--force-run", crate::tray::BACKGROUND_ARG],
    };
    Cmd::new(setup, args)
}

/// What starts the new version where no installer does it.
pub fn start_command(program: &Path, when: When) -> Option<Cmd> {
    match when {
        When::Button => Some(Cmd::new(program, [] as [&str; 0])),
        When::Quit => None,
        When::Hidden => Some(Cmd::new(program, [crate::tray::BACKGROUND_ARG])),
    }
}

/// Where a program is, by name.
pub type Finds<'a> = &'a dyn Fn(&str) -> Option<PathBuf>;

/// A package's install, and what to try when it fails for a missing dependency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub install: Cmd,
    pub repair: Option<Cmd>,
}

/// electron-updater's DebUpdater and RpmUpdater: the same managers in the same order with the same
/// arguments. Its ELECTRON_BUILDER_LINUX_PACKAGE_MANAGER is not read.
pub fn package_plan(rpm: bool, file: &Path, root: bool, find: Finds) -> Result<Plan, InstallError> {
    let known: &[(&str, &[&str])] = if rpm {
        &[
            ("zypper", &["--non-interactive", "--no-refresh", "install", "--allow-unsigned-rpm", "-f"]),
            ("dnf", &["install", "--nogpgcheck", "-y"]),
            ("yum", &["install", "--nogpgcheck", "-y"]),
            ("rpm", &["-Uvh", "--replacepkgs", "--replacefiles", "--nodeps"]),
        ]
    } else {
        &[
            ("dpkg", &["-i"]),
            (
                "apt",
                &["install", "-y", "--allow-unauthenticated", "--allow-downgrades", "--allow-change-held-packages"],
            ),
        ]
    };
    let (name, program, args) = known
        .iter()
        .find_map(|(name, args)| Some((*name, find(name)?, *args)))
        .ok_or(InstallError::NoPackageManager)?;
    let mut install = Cmd::new(program, args);
    install.args.push(file.into());
    let repair = (name == "dpkg")
        .then(|| find("apt-get"))
        .flatten()
        .map(|apt| as_root(Cmd::new(apt, ["install", "-f", "-y"]), root, find));
    Ok(Plan { install: as_root(install, root, find), repair })
}

/// The command asked for as root, through the first of electron-updater's list that is there.
/// pkexec and sudo take the arguments as they are; the older three take one line for a shell.
fn as_root(cmd: Cmd, root: bool, find: Finds) -> Cmd {
    const WHY: &str = "Dota 2 Mod Manager would like to update";
    if root {
        return cmd;
    }
    let found = ["gksudo", "kdesudo", "pkexec", "beesu"].iter().find_map(|n| Some((*n, find(n)?)));
    let (name, program) = found.unwrap_or_else(|| ("sudo", find("sudo").unwrap_or_else(|| "sudo".into())));
    let mut args: Vec<OsString> = match name {
        "gksudo" => vec!["--message".into(), WHY.into()],
        "kdesudo" => vec!["--comment".into(), WHY.into(), "-c".into()],
        "pkexec" => vec!["--disable-internal-agent".into()],
        _ => vec![],
    };
    if matches!(name, "pkexec" | "sudo") {
        args.push(cmd.program.into());
        args.extend(cmd.args);
    } else {
        args.push(shell_line(&cmd));
    }
    Cmd { program, args }
}

/// A command as one line of sh, every word quoted.
fn shell_line(cmd: &Cmd) -> OsString {
    let words = std::iter::once(cmd.program.as_os_str()).chain(cmd.args.iter().map(OsString::as_os_str));
    let quoted: Vec<String> = words.map(|w| format!("'{}'", w.to_string_lossy().replace('\'', r"'\''"))).collect();
    quoted.join(" ").into()
}

/// Run a plan, each command through `run`.
pub fn run_plan(plan: &Plan, run: &mut dyn FnMut(&Cmd) -> Ended) -> Result<(), InstallError> {
    let mut last = String::new();
    for cmd in std::iter::once(&plan.install).chain(&plan.repair) {
        let (code, said) = run(cmd).map_err(InstallError::Failed)?;
        match code {
            Some(0) => return Ok(()),
            // the password window was closed or refused: asking for it again is no repair
            Some(126 | 127) if cmd.program.file_name() == Some(OsStr::new("pkexec")) => {
                return Err(InstallError::NotAllowed)
            }
            code => {
                let code = code.map_or("a signal".to_string(), |c| format!("code {c}"));
                last = format!("{} ended with {code}: {said}", cmd.program.display());
            }
        }
    }
    Err(InstallError::Failed(last))
}

/// PATH without its relative folders: a program beside the current folder must not be run as root.
fn absolute_only(path: &OsStr) -> OsString {
    std::env::join_paths(std::env::split_paths(path).filter(|p| p.is_absolute())).unwrap_or_default()
}

fn on_path(name: &str) -> Option<PathBuf> {
    let path = absolute_only(&std::env::var_os("PATH")?);
    std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.is_file())
}

/// Whether this process is root: /proc/self belongs to whoever runs it.
fn is_root() -> bool {
    #[cfg(target_os = "linux")]
    {
        std::fs::metadata("/proc/self").is_ok_and(|m| std::os::unix::fs::MetadataExt::uid(&m) == 0)
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// The fetched file, open and still the one the feed described: it has lain on the disk since,
/// where any program could write. On Windows nothing can change it while this handle lives.
fn open_checked(ready: &Ready) -> Result<File, InstallError> {
    let mut how = std::fs::OpenOptions::new();
    how.read(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut how, 1); // FILE_SHARE_READ
    let mut f = while_held(|| how.open(&ready.path)).map_err(|e| match e.kind() {
        ErrorKind::NotFound => InstallError::Damaged,
        _ => InstallError::Failed(format!("{}: {e}", ready.path.display())),
    })?;
    let failed = |e: std::io::Error| InstallError::Failed(e.to_string());
    if sha512_of(&mut f).map_err(failed)? != ready.sha512 {
        return Err(InstallError::Damaged);
    }
    f.rewind().map_err(failed)?;
    Ok(f)
}

/// Put what `new` reads in the place of `target`: written beside it, so on the same disk, checked
/// as it is written, and renamed over it. Until the rename the old file is whole, and after it the
/// new one is. A link is followed, and stays one.
pub fn replace_program(new: &mut dyn Read, sha512: &[u8], target: &Path) -> Result<(), InstallError> {
    let target = std::fs::canonicalize(target)
        .map_err(|e| InstallError::Failed(format!("{}: {e}", target.display())))?;
    let (Some(dir), Some(name)) = (target.parent(), target.file_name()) else {
        return Err(InstallError::Failed(format!("{} is not a file", target.display())));
    };
    let mut beside = OsString::from(".");
    beside.push(name);
    beside.push(".d2mm-new");
    let beside = dir.join(beside);
    let failed = |e: std::io::Error| match e.kind() {
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => InstallError::ReadOnly(dir.to_path_buf()),
        _ => InstallError::Failed(format!("{}: {e}", target.display())),
    };
    // a run that died here left one
    let _ = std::fs::remove_file(&beside);
    let mut write = || -> Result<(), InstallError> {
        let mut out = File::create_new(&beside).map_err(failed)?;
        let mut sum = Sha512::new();
        let mut buf = vec![0; 1 << 16];
        loop {
            let n = new.read(&mut buf).map_err(failed)?;
            if n == 0 {
                break;
            }
            sum.update(&buf[..n]);
            out.write_all(&buf[..n]).map_err(failed)?;
        }
        if sum.finalize()[..] != *sha512 {
            return Err(InstallError::Damaged);
        }
        #[cfg(unix)]
        out.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o755)).map_err(failed)?;
        out.sync_all().map_err(failed)?;
        drop(out);
        std::fs::rename(&beside, &target).map_err(failed)
    };
    let done = write();
    if done.is_err() {
        let _ = std::fs::remove_file(&beside);
    }
    done
}

/// Install a fetched version. What comes back is started by the caller as the last thing it does,
/// once it has let go of whatever stops a second copy; None when nothing is to be started, or an
/// installer that waits for this program to end does it.
pub fn install(way: &Way, ready: &Ready, when: When) -> Result<Option<Cmd>, InstallError> {
    let mut file = open_checked(ready)?;
    match way {
        Way::Nsis => {
            // `file` stays open until the installer runs, so what was checked is what is started
            nsis_command(&ready.path, when).start().map_err(InstallError::Failed)?;
            Ok(None)
        }
        Way::AppImage(target) => {
            replace_program(&mut file, &ready.sha512, target)?;
            Ok(start_command(target, when))
        }
        Way::Deb(program) | Way::Rpm(program) => {
            let plan = package_plan(matches!(way, Way::Rpm(_)), &ready.path, is_root(), &on_path)?;
            run_plan(&plan, &mut Cmd::run)?;
            Ok(start_command(program, when))
        }
        Way::Manual | Way::Portable | Way::Never(_) => Err(InstallError::Nothing),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update_http::testing::{bytes, sum, temp};

    fn words(c: &Cmd) -> Vec<String> {
        std::iter::once(c.program.as_os_str())
            .chain(c.args.iter().map(OsString::as_os_str))
            .map(|w| w.to_string_lossy().into_owned())
            .collect()
    }

    fn linux(package: Option<&str>, appimage: bool) -> CopyFacts {
        CopyFacts {
            exe: "/tmp/.mount_x/usr/bin/dota2-mod-manager".into(),
            appimage: appimage.then(|| "/home/u/D2MM.AppImage".into()),
            appdir: appimage.then(|| "/tmp/.mount_x".into()),
            package: package.map(String::from),
            ..CopyFacts::default()
        }
    }

    #[test]
    fn each_copy_knows_how_it_is_updated() {
        let win = CopyFacts { exe: "C:/x/Dota 2 Mod Manager.exe".into(), ..CopyFacts::default() };
        assert_eq!(way_of(Os::Windows, &win), Way::Nsis);
        assert_eq!(way_of(Os::Windows, &CopyFacts { portable: true, ..win.clone() }), Way::Portable);
        let mac = CopyFacts { exe: "/Applications/D2MM.app/Contents/MacOS/mm-gpui".into(), ..CopyFacts::default() };
        assert_eq!(way_of(Os::Mac, &mac), Way::Manual);
        assert!(!way_of(Os::Mac, &win).looks());

        let exe = linux(None, false).exe;
        assert_eq!(way_of(Os::Linux, &linux(None, true)), Way::AppImage("/home/u/D2MM.AppImage".into()));
        assert_eq!(way_of(Os::Linux, &linux(Some("deb\n"), false)), Way::Deb(exe.clone()));
        assert_eq!(way_of(Os::Linux, &linux(Some("rpm"), true)), Way::Rpm(exe));
        // $APPIMAGE of the program it was started from
        let other = CopyFacts { exe: "/opt/d2mm/dota2-mod-manager".into(), ..linux(None, true) };
        for f in [other, linux(Some("pacman"), true), linux(None, false)] {
            assert!(!way_of(Os::Linux, &f).looks(), "{f:?}");
        }
    }

    #[test]
    fn a_build_out_of_a_checkout_or_in_a_sandbox_never_updates() {
        for os in [Os::Windows, Os::Linux, Os::Mac] {
            let base = CopyFacts { portable: true, ..linux(Some("deb"), true) };
            for f in [
                CopyFacts { debug: true, ..base.clone() },
                CopyFacts { in_target: true, ..base.clone() },
                CopyFacts { jailed: true, ..base.clone() },
            ] {
                assert!(!way_of(os, &f).looks(), "{os:?} {f:?}");
            }
        }
        // the test itself is one
        assert!(!this_copy().looks());
    }

    #[test]
    fn the_windows_installer_gets_the_flags_it_reads() {
        let args = |when| words(&nsis_command(Path::new("Setup.exe"), when))[1..].join(" ");
        assert_eq!(args(When::Button), "--updated /S --force-run");
        assert_eq!(args(When::Quit), "--updated /S");
        assert_eq!(args(When::from(How::RestartHidden)), "--updated /S --force-run --background");
        assert_eq!(When::from(How::NoRestart), When::Quit);
    }

    #[test]
    fn after_an_appimage_or_a_package_the_program_starts_unless_the_person_quit() {
        let p = Path::new("/home/u/D2MM.AppImage");
        assert_eq!(start_command(p, When::Quit), None);
        assert_eq!(words(&start_command(p, When::Button).unwrap()), ["/home/u/D2MM.AppImage"]);
        assert_eq!(words(&start_command(p, When::Hidden).unwrap())[1..], ["--background"]);
    }

    /// A system with only these programs, all in /usr/bin.
    fn has(names: &'static [&'static str]) -> impl Fn(&str) -> Option<PathBuf> {
        move |n| names.contains(&n).then(|| PathBuf::from(format!("/usr/bin/{n}")))
    }

    #[test]
    fn a_deb_goes_through_dpkg_and_then_apt() {
        let file = Path::new("/home/u/my mods/it's.deb");
        let plan = |names, root| package_plan(false, file, root, &has(names));
        let p = plan(&["pkexec", "dpkg", "apt", "apt-get"], false).unwrap();
        assert_eq!(
            words(&p.install),
            ["/usr/bin/pkexec", "--disable-internal-agent", "/usr/bin/dpkg", "-i", "/home/u/my mods/it's.deb"]
        );
        assert_eq!(
            words(&p.repair.unwrap()),
            ["/usr/bin/pkexec", "--disable-internal-agent", "/usr/bin/apt-get", "install", "-f", "-y"]
        );
        let p = plan(&["apt"], true).unwrap();
        assert_eq!(words(&p.install)[..3], ["/usr/bin/apt", "install", "-y"]);
        assert_eq!((words(&p.install).last().unwrap().as_str(), p.repair), ("/home/u/my mods/it's.deb", None));
        assert_eq!(plan(&["pkexec"], false), Err(InstallError::NoPackageManager));
    }

    #[test]
    fn an_rpm_goes_through_the_first_manager_there_is() {
        let file = Path::new("/c/a.rpm");
        for (names, want) in [
            (
                &["rpm", "yum", "dnf", "zypper"][..],
                "/usr/bin/zypper --non-interactive --no-refresh install --allow-unsigned-rpm -f /c/a.rpm",
            ),
            (&["rpm", "yum", "dnf"], "/usr/bin/dnf install --nogpgcheck -y /c/a.rpm"),
            (&["rpm", "yum"], "/usr/bin/yum install --nogpgcheck -y /c/a.rpm"),
            (&["rpm"], "/usr/bin/rpm -Uvh --replacepkgs --replacefiles --nodeps /c/a.rpm"),
        ] {
            assert_eq!(words(&package_plan(true, file, true, &has(names)).unwrap().install).join(" "), want);
        }
    }

    #[test]
    fn root_is_asked_for_in_electron_updaters_order() {
        let file = Path::new("/c/it's $HOME.deb");
        let line = |names| words(&package_plan(false, file, false, &has(names)).unwrap().install);
        let quoted = r"'/usr/bin/dpkg' '-i' '/c/it'\''s $HOME.deb'";
        let why = "Dota 2 Mod Manager would like to update";
        assert_eq!(
            line(&["dpkg", "sudo", "beesu", "pkexec", "kdesudo", "gksudo"]),
            ["/usr/bin/gksudo", "--message", why, quoted]
        );
        assert_eq!(
            line(&["dpkg", "sudo", "beesu", "pkexec", "kdesudo"]),
            ["/usr/bin/kdesudo", "--comment", why, "-c", quoted]
        );
        assert_eq!(line(&["dpkg", "sudo", "beesu", "pkexec"])[0], "/usr/bin/pkexec");
        assert_eq!(line(&["dpkg", "sudo", "beesu"]), ["/usr/bin/beesu", quoted]);
        assert_eq!(line(&["dpkg", "sudo"]), ["/usr/bin/sudo", "/usr/bin/dpkg", "-i", "/c/it's $HOME.deb"]);
    }

    #[test]
    fn a_failed_dpkg_is_repaired_and_a_refused_password_is_not_asked_again() {
        let plan =
            package_plan(false, Path::new("/c/a.deb"), false, &has(&["pkexec", "dpkg", "apt-get"])).unwrap();
        let go = |codes: &[i32]| {
            let mut ran = 0;
            let r = run_plan(&plan, &mut |_| {
                ran += 1;
                Ok((Some(codes[ran - 1]), "why".into()))
            });
            (r, ran)
        };
        assert_eq!(go(&[0]), (Ok(()), 1));
        assert_eq!(go(&[1, 0]), (Ok(()), 2));
        assert_eq!(go(&[126]), (Err(InstallError::NotAllowed), 1));
        assert!(matches!(go(&[1, 100]), (Err(InstallError::Failed(e)), 2) if e.contains("code 100")));
    }

    #[test]
    fn an_appimage_is_replaced_whole_or_not_at_all() {
        let dir = temp("update-install");
        let target = dir.join("My Manager.AppImage");
        std::fs::write(&target, b"old").unwrap();
        let new = bytes(200_000);
        assert_eq!(replace_program(&mut &new[..], &sum(b"other"), &target), Err(InstallError::Damaged));
        assert_eq!(std::fs::read(&target).unwrap(), b"old");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "nothing is left beside it");
        replace_program(&mut &new[..], &sum(&new), &target).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), new);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&target).unwrap().permissions().mode() & 0o777, 0o755);
        }
        assert!(replace_program(&mut &new[..], &sum(&new), &dir.join("gone.AppImage")).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The rename itself refused: on Windows by a program holding the old file, elsewhere by a
    /// folder without the right to write (which root has anyway).
    #[test]
    fn a_place_that_cannot_be_written_keeps_the_old_file_and_is_named() {
        if is_root() {
            return;
        }
        let dir = temp("update-install");
        let target = dir.join("a.AppImage");
        std::fs::write(&target, b"old").unwrap();
        #[cfg(windows)]
        let held = std::os::windows::fs::OpenOptionsExt::share_mode(std::fs::OpenOptions::new().read(true), 1)
            .open(&target)
            .unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(0o555)).unwrap();
        let e = replace_program(&mut &b"new"[..], &sum(b"new"), &target).unwrap_err();
        assert!(matches!(&e, InstallError::ReadOnly(_)), "{e:?}");
        #[cfg(windows)]
        drop(held);
        #[cfg(unix)]
        std::fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"old");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}
