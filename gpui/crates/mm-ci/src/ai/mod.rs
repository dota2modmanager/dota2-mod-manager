//! AI workflow helpers: headless worker runner, quiet command runner, and PreToolUse hook.

pub mod delegate_nudge;
pub mod quiet;
pub mod worker;

use std::process::Command;

/// `cmd` for the system's shell. cmd.exe reads its line as it stands: quoted the usual way, a
/// command with quotes of its own would reach it with backslashes in front of them.
fn shell(cmd: &str) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new(std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".into()));
        c.args(["/d", "/s", "/c"]).raw_arg(format!("\"{cmd}\""));
        c
    }
    #[cfg(not(windows))]
    {
        let mut c = Command::new("sh");
        c.args(["-c", cmd]);
        c
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_command_with_quotes_reaches_the_program_as_it_was_typed() {
        let out = super::shell("git config --get-regexp \"^no such (key)$\" || echo \"a b\"").output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim().trim_matches('"'), "a b");
    }
}
