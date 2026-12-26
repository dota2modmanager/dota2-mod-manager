//! PreToolUse hook (`mm-ci delegate-nudge`): reminds the main session to delegate check loops
//! and heavy reads to subagents.
//!
//! Replaces `gpui/ai/hooks/delegate-nudge.js`. Never blocks a command; always exits 0.

use std::io::{self, Read};
use std::sync::OnceLock;

use regex::Regex;
use serde_json::{json, Value};

use crate::Out;

const CHECKER_MSG: &str = "Delegation: a check loop belongs to the `checker` agent, which returns at most 8 lines. Run it here only as a one-off final check.";
const SCOUT_MSG: &str = "Delegation: heavy reading belongs to the `scout` agent. Ask it for a summary of at most 30 lines instead of pulling the raw output here.";

/// Pure decision function: takes raw stdin JSON and returns the exact JSON payload to emit (if any).
pub fn evaluate(stdin_text: &str) -> Option<String> {
    let trimmed = if stdin_text.trim().is_empty() { "{}" } else { stdin_text };
    let input: Value = serde_json::from_str(trimmed).ok()?;
    if input.get("agent_id").is_some_and(mm_core::js::truthy) {
        return None;
    }
    let cmd = match input.pointer("/tool_input/command") {
        Some(Value::String(s)) => s.clone(),
        Some(v) if !v.is_null() => mm_core::js::string(v),
        _ => String::new(),
    };

    static CHECK_RE: OnceLock<Regex> = OnceLock::new();
    static READ_RE: OnceLock<Regex> = OnceLock::new();
    let check_re = CHECK_RE.get_or_init(|| Regex::new(r"cargo\s+(test|clippy)\b").unwrap());
    let read_re =
        READ_RE.get_or_init(|| Regex::new(r"gh\s+run\s+view[^|;&]*--log|gh\s+pr\s+diff|items_game|\.log\b").unwrap());

    let msg = if check_re.is_match(&cmd) {
        CHECKER_MSG
    } else if read_re.is_match(&cmd) {
        SCOUT_MSG
    } else {
        return None;
    };

    let payload = json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "additionalContext": msg,
        }
    });
    Some(mm_core::js::stringify(&payload, ""))
}

pub fn run(_args: &[String], out: Out) -> Result<u8, String> {
    let mut buf = String::new();
    let _ = io::stdin().read_to_string(&mut buf);
    if let Some(reply) = evaluate(&buf) {
        out.write_all(reply.as_bytes()).map_err(|e| e.to_string())?;
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nudges_on_cargo_checks_and_heavy_reads_only_in_main_session() {
        let cargo = evaluate(r#"{"tool_input":{"command":"cargo test -p mm-core"}}"#).unwrap();
        let v: Value = serde_json::from_str(&cargo).unwrap();
        assert_eq!(v["hookSpecificOutput"]["hookEventName"], "PreToolUse");
        assert!(v["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap()
            .contains("checker"));

        let clippy = evaluate(r#"{"tool_input":{"command":"cargo   clippy --workspace"}}"#).unwrap();
        assert!(clippy.contains("checker"));

        let heavy = evaluate(r#"{"tool_input":{"command":"gh run view 123 --log"}}"#).unwrap();
        assert!(heavy.contains("scout"));
        assert!(evaluate(r#"{"tool_input":{"command":"gh pr diff 99"}}"#)
            .unwrap()
            .contains("scout"));
        assert!(evaluate(r#"{"tool_input":{"command":"rg foo items_game.txt"}}"#)
            .unwrap()
            .contains("scout"));
        assert!(evaluate(r#"{"tool_input":{"command":"cat out.log"}}"#)
            .unwrap()
            .contains("scout"));

        // Subagents are never nudged
        assert!(evaluate(r#"{"agent_id":"sub-1","tool_input":{"command":"cargo test"}}"#).is_none());
        // Unrelated commands and invalid JSON produce nothing
        assert!(evaluate(r#"{"tool_input":{"command":"git status"}}"#).is_none());
        assert!(evaluate("not json").is_none());
        assert!(evaluate("").is_none());
        // Piped gh run view before --log should not match [^|;&]*--log
        assert!(evaluate(r#"{"tool_input":{"command":"gh run view 1 | grep --log"}}"#).is_none());
    }
}
