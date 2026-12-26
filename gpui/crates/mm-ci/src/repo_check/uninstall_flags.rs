//! Rules ported from `test/uninstall-flags.test.js`: the NSIS uninstaller and `uninstall.rs`
//! agree on update flags and exit codes.

use super::{Problem, Repo, Rule};

const RUST_FILE: &str = "gpui/crates/mm-core/src/install/uninstall.rs";
const NSI_FILE: &str = "gpui/installer/windows/installer.nsi";

pub fn rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "uninstall/update-flags-match",
            run: update_flags_match,
        },
        Rule {
            id: "uninstall/exit-codes-handled",
            run: exit_codes_handled,
        },
    ]
}

fn extract_on_init(nsi: &str) -> Option<&str> {
    let start_marker = "\nFunction un.onInit\n";
    let start = nsi.find(start_marker)? + start_marker.len();
    let end = nsi[start..].find("\nFunctionEnd\n")?;
    Some(&nsi[start..start + end])
}

fn parse_update_flags(rust: &str) -> Option<Vec<String>> {
    let pos = rust.find("UPDATE_FLAGS: [&str;")?;
    let eq = rust[pos..].find("= [")?;
    let body_start = pos + eq + 3;
    let body_end = rust[body_start..].find(']')?;
    let body = &rust[body_start..body_start + body_end];
    let mut flags = Vec::new();
    let mut i = 0;
    while let Some(q1) = body[i..].find('"') {
        let s = i + q1 + 1;
        let q2 = body[s..].find('"')?;
        flags.push(body[s..s + q2].to_string());
        i = s + q2 + 1;
    }
    Some(flags)
}

fn find_quiet_return(on_init: &str) -> Option<usize> {
    let mut search = 0;
    while let Some(rel) = on_init[search..].find("${If} ${Silent}\n") {
        let start = search + rel;
        let rest = &on_init[start + "${If} ${Silent}\n".len()..];
        let mut lines = rest.split('\n');
        let l1 = lines.next().unwrap_or("").trim_start();
        let l2 = lines.next().unwrap_or("").trim_start();
        if l1 == "${OrIf} $IsUpdate = 1" && l2 == "${OrIf} $KeepAppData = 1" {
            for line in lines {
                if line.trim() == "Return" {
                    return Some(start);
                }
            }
        }
        search = start + 1;
    }
    None
}

fn update_flags_match(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "uninstall/update-flags-match";
    let rust = match repo.read_lf(RUST_FILE) {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, RUST_FILE, e)],
    };
    let nsi = match repo.read_lf(NSI_FILE) {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, NSI_FILE, e)],
    };

    let mut out = Vec::new();
    match parse_update_flags(&rust) {
        Some(mut flags) => {
            flags.sort();
            if flags != ["--updated", "/KEEP_APP_DATA", "/S"] {
                out.push(Problem::new(
                    ID,
                    RUST_FILE,
                    format!(
                        "UPDATE_FLAGS {:?} disagrees with expected [\"--updated\", \"/KEEP_APP_DATA\", \"/S\"]",
                        flags
                    ),
                ));
            }
        }
        None => out.push(Problem::new(ID, RUST_FILE, "could not find UPDATE_FLAGS array")),
    }

    let Some(on_init) = extract_on_init(&nsi) else {
        out.push(Problem::new(ID, NSI_FILE, "missing `Function un.onInit` block"));
        return out;
    };

    let Some(quiet_idx) = find_quiet_return(on_init) else {
        out.push(Problem::new(
            ID,
            NSI_FILE,
            "un.onInit no longer returns early on Silent / $IsUpdate / $KeepAppData",
        ));
        return out;
    };

    match on_init.find("--uninstall'") {
        Some(asked) if asked > quiet_idx => {}
        Some(_) => out.push(Problem::new(
            ID,
            NSI_FILE,
            "the app is started with --uninstall before an update run is ruled out",
        )),
        None => out.push(Problem::new(
            ID,
            NSI_FILE,
            "un.onInit does not invoke the app with --uninstall",
        )),
    }

    for (flag, var) in [("--updated", "$IsUpdate"), ("/KEEP_APP_DATA", "$KeepAppData")] {
        let needle = format!(r#"ReadFlag "un." "{flag}" {var}"#);
        match on_init.find(&needle) {
            Some(at) if at < quiet_idx => {}
            _ => out.push(Problem::new(
                ID,
                NSI_FILE,
                format!("{flag} is not read into {var} before the update check"),
            )),
        }
    }
    out
}

fn parse_const_code(rust: &str, name: &str) -> Option<String> {
    let needle = format!("{name}: i32 = ");
    let pos = rust.find(&needle)? + needle.len();
    let rest = &rust[pos..];
    let end = rest.find(';')?;
    let digits = rest[..end].trim();
    (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then(|| digits.to_string())
}

fn block_for_code<'a>(answers: &'a str, code: &str) -> Option<&'a str> {
    let head = format!("${{If}} $0 = {code}\n");
    let start = answers.find(&head)? + head.len();
    let end = answers[start..].find("${EndIf}")?;
    Some(&answers[start..start + end])
}

fn has_word(text: &str, word: &str) -> bool {
    let bytes = text.as_bytes();
    let mut pos = 0;
    while let Some(rel) = text[pos..].find(word) {
        let at = pos + rel;
        let end = at + word.len();
        let left_ok = at == 0 || !(bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_');
        let right_ok = end == bytes.len() || !(bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_');
        if left_ok && right_ok {
            return true;
        }
        pos = at + 1;
    }
    false
}

fn exit_codes_handled(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "uninstall/exit-codes-handled";
    let rust = match repo.read_lf(RUST_FILE) {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, RUST_FILE, e)],
    };
    let nsi = match repo.read_lf(NSI_FILE) {
        Ok(s) => s,
        Err(e) => return vec![Problem::new(ID, NSI_FILE, e)],
    };
    let Some(on_init) = extract_on_init(&nsi) else {
        return vec![Problem::new(ID, NSI_FILE, "missing `Function un.onInit` block")];
    };
    let Some(asked) = on_init.find("--uninstall'") else {
        return vec![Problem::new(
            ID,
            NSI_FILE,
            "un.onInit does not invoke the app with --uninstall",
        )];
    };
    let answers = &on_init[asked..];
    let mut out = Vec::new();

    match parse_const_code(&rust, "UNINSTALL_CANCELLED") {
        Some(code) => {
            let ok = block_for_code(answers, &code).is_some_and(|b| has_word(b, "Quit"));
            if !ok {
                out.push(Problem::new(
                    ID,
                    NSI_FILE,
                    format!("exit code {code} (UNINSTALL_CANCELLED) does not Quit the uninstaller"),
                ));
            }
        }
        None => out.push(Problem::new(
            ID,
            RUST_FILE,
            "missing `UNINSTALL_CANCELLED: i32 = ...;` constant",
        )),
    }

    match parse_const_code(&rust, "UNINSTALL_WIPE_DATA") {
        Some(code) => {
            let ok = block_for_code(answers, &code).is_some_and(|b| b.contains("StrCpy $WipeData 1"));
            if !ok {
                out.push(Problem::new(
                    ID,
                    NSI_FILE,
                    format!("exit code {code} (UNINSTALL_WIPE_DATA) does not set `StrCpy $WipeData 1`"),
                ));
            }
        }
        None => out.push(Problem::new(
            ID,
            RUST_FILE,
            "missing `UNINSTALL_WIPE_DATA: i32 = ...;` constant",
        )),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo_check::MemRepo;

    fn base_repo() -> MemRepo {
        let rust = r#"
pub const UNINSTALL_CANCELLED: i32 = 3;
pub const UNINSTALL_WIPE_DATA: i32 = 4;
pub const UPDATE_FLAGS: [&str; 3] = ["--updated", "/KEEP_APP_DATA", "/S"];
"#;
        let nsi = r#"
Function un.onInit
  !insertmacro ReadFlag "un." "--updated" $IsUpdate
  !insertmacro ReadFlag "un." "/KEEP_APP_DATA" $KeepAppData
  ${If} ${Silent}
  ${OrIf} $IsUpdate = 1
  ${OrIf} $KeepAppData = 1
    Return
  ${EndIf}
  ExecWait '"$INSTDIR\app.exe" --uninstall' $0
  ${If} $0 = 3
    Quit
  ${EndIf}
  ${If} $0 = 4
    StrCpy $WipeData 1
  ${EndIf}
FunctionEnd
"#;
        MemRepo::new().with_file(RUST_FILE, rust).with_file(NSI_FILE, nsi)
    }

    #[test]
    fn update_flags_match_passes_and_catches_reordered_or_missing_flags() {
        let mut repo = base_repo();
        assert!(update_flags_match(&repo).is_empty());

        repo.set_file(RUST_FILE, r#"pub const UPDATE_FLAGS: [&str; 2] = ["--updated", "/S"];"#);
        assert_eq!(update_flags_match(&repo).len(), 1);
    }

    #[test]
    fn exit_codes_handled_passes_and_catches_mismatched_code() {
        let mut repo = base_repo();
        assert!(exit_codes_handled(&repo).is_empty());

        repo.set_file(
            RUST_FILE,
            "pub const UNINSTALL_CANCELLED: i32 = 9;\npub const UNINSTALL_WIPE_DATA: i32 = 4;\n",
        );
        let probs = exit_codes_handled(&repo);
        assert_eq!(probs.len(), 1);
        assert!(probs[0].message.contains("UNINSTALL_CANCELLED"));
    }
}
