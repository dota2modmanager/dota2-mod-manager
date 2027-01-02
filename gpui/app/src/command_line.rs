//! The commands of mm-core's cli (`--list`, `--install` and the rest): run to an exit code before any window or
//! tray exists. The data folder is held meanwhile, as a window holds it, so neither writes the
//! library under the other.

use std::sync::Arc;

use mm_core::cli::{self, Io, Parsed};

/// The command on this command line run to its exit code, or None for an ordinary start and for the
/// uninstaller's run, which has a window of its own.
pub fn run(argv: &[String]) -> Option<i32> {
    let parsed = asked(argv)?;
    crate::system::attach_console();
    let user_data = crate::data::real_user_data();
    let _held = match (&parsed, crate::single::hold(&user_data)) {
        (Parsed::Usage(_), _) => None,
        (Parsed::Run(_), Ok(held)) => Some(held),
        (Parsed::Run(_), Err(_)) => {
            cli::Stdio.err(cli::BUSY_LINE);
            return Some(cli::BUSY);
        }
    };
    Some(cli::main(parsed, crate::backend::options(user_data, false), Arc::new(cli::Stdio)))
}

/// What the command line asks for without a window, if anything.
pub fn asked(argv: &[String]) -> Option<Parsed> {
    if mm_core::uninstall::is_uninstall_run(argv) { None } else { cli::command(argv) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_uninstallers_run_is_no_command() {
        let argv = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(asked(&argv(&["app", "--list"])).is_some());
        assert!(asked(&argv(&["app", "--uninstall", "--list"])).is_none());
        assert!(asked(&argv(&["app", "d2mm://preset/x"])).is_none());
    }
}
