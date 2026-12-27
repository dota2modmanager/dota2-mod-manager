//! Release build, signing, token injection, tag matching and Mac-release update filter rules.

use super::{re, read_wf, release_jobs, require_job, steps_of, wf_path, RELEASE_YML};
use crate::release::state::SIGNING_POLICY;
use crate::repo_check::{Problem, Repo, Rule};

const BUILDERS: [(&str, &str); 3] = [
    ("windows", "package-win"),
    ("linux", "package-linux"),
    ("macos", "package-mac"),
];

pub fn rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "workflows/release-signing-policy",
            run: release_signing_policy,
        },
        Rule {
            id: "workflows/release-single-signer",
            run: release_single_signer,
        },
        Rule {
            id: "workflows/release-tokens-and-pack",
            run: release_tokens_and_pack,
        },
        Rule {
            id: "workflows/release-tag-matches-version",
            run: release_tag_matches_version,
        },
        Rule {
            id: "workflows/update-skips-mac-release",
            run: update_skips_mac_release,
        },
    ]
}

/// Every release page ends with the code signing policy, on both roads the notes take.
///
/// The draft gets it when it opens, and notify when it finds the page empty; the Discord post drops it.
fn release_signing_policy(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/release-signing-policy";
    let text = match read_wf(repo, ID, "release.yml") {
        Ok(s) => s,
        Err(p) => return vec![p],
    };
    let needle = format!("echo '{SIGNING_POLICY}'; }} >> notes.md");
    let count = text.split('\n').filter(|l| l.contains(&needle)).count();
    if count != 2 {
        return vec![Problem::new(
            ID,
            RELEASE_YML,
            format!("expected 2 notes steps appending SIGNING_POLICY, found {count}"),
        )];
    }
    Vec::new()
}

/// One job signs and opens the draft, once every build is there.
fn release_single_signer(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/release-single-signer";
    let (_, graph) = match release_jobs(repo, ID) {
        Ok(v) => v,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    let Some(draft) = graph.jobs.get("draft") else {
        return vec![Problem::new(ID, RELEASE_YML, "release.yml has no draft job")];
    };
    let mut needs = draft.needs.clone();
    needs.sort();
    let want_needs = ["gate", "linux", "passed", "program", "rust", "windows"];
    if needs.iter().map(String::as_str).collect::<Vec<_>>() != want_needs {
        out.push(Problem::new(
            ID,
            RELEASE_YML,
            format!("draft needs {needs:?}, expected {want_needs:?}"),
        ));
    }
    let signers: Vec<&str> = graph
        .jobs
        .iter()
        .filter(|(_, j)| j.body.contains("secrets.TAURI_SIGNING_PRIVATE_KEY"))
        .map(|(n, _)| n.as_str())
        .collect();
    if signers != ["draft"] {
        out.push(Problem::new(
            ID,
            RELEASE_YML,
            format!("TAURI_SIGNING_PRIVATE_KEY must be handed only to draft, found {signers:?}"),
        ));
    }
    let steps = steps_of(&draft.body);
    let patterns = [
        re!(r"actions/download-artifact@"),
        re!(r"no build brought"),
        re!(r"signer sign[\s\S]*mm-ci tauri-release verify \$SIGNED"),
        re!(r"gh release create"),
        re!(r#"gh release upload "\$TAG" \$FILES"#),
        re!(r"releases carry the tag"),
    ];
    let order: Vec<Option<usize>> = patterns
        .iter()
        .map(|rx| steps.iter().position(|s| rx.is_match(s)))
        .collect();
    let ordered = order.iter().enumerate().all(|(i, at)| match (at, i) {
        (Some(idx), 0) => *idx < steps.len(),
        (Some(idx), _) => order[i - 1].is_some_and(|prev| *idx > prev),
        (None, _) => false,
    });
    if !ordered {
        out.push(Problem::new(
            ID,
            RELEASE_YML,
            format!("draft steps out of order or missing: {order:?}"),
        ));
    }
    // The key is in the step that signs, not in the job header.
    let key_steps = steps
        .iter()
        .filter(|s| s.contains("TAURI_SIGNING_PRIVATE_KEY:"))
        .count();
    if key_steps != 1 {
        out.push(Problem::new(
            ID,
            RELEASE_YML,
            format!("expected TAURI_SIGNING_PRIVATE_KEY in exactly 1 step, found {key_steps}"),
        ));
    }
    if draft
        .body
        .split("\n    steps:\n")
        .next()
        .unwrap_or("")
        .contains("TAURI")
    {
        out.push(Problem::new(
            ID,
            RELEASE_YML,
            "draft job header mentions TAURI outside the signing step",
        ));
    }
    if let Some(create_idx) = order[3] {
        if !re!(r#"elif \[ -n "\$have" \]; then\n[^\n]*already public[^\n]*\n\s+exit 1"#).is_match(&steps[create_idx]) {
            out.push(Problem::new(
                ID,
                RELEASE_YML,
                "a run started again could add to a public release",
            ));
        }
    }
    if let Some(check_idx) = order[5] {
        if !re!(r"for want in \$FILES \$\(printf '%s\.sig ' \$SIGNED\)").is_match(&steps[check_idx]) {
            out.push(Problem::new(
                ID,
                RELEASE_YML,
                "draft verification does not check every file in $FILES and $SIGNED.sig",
            ));
        }
    }
    out
}

/// Each release job gives the program its tokens before it builds it, and packs what it built as
/// the tag says.
///
/// `gpui/app/build.rs` builds both tokens in. A token written after cargo ran is in no copy of the
/// release, and nothing fails: the build only warns, and that build counts and sends nothing.
fn release_tokens_and_pack(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/release-tokens-and-pack";
    let text = match read_wf(repo, ID, "release.yml") {
        Ok(s) => s,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    for (name, tool) in BUILDERS {
        let body = match require_job(&text, "release.yml", name, ID) {
            Ok(b) => b,
            Err(p) => {
                out.push(p);
                continue;
            }
        };
        let steps = steps_of(&body);
        let build = steps
            .iter()
            .position(|s| s.contains("run: cargo build --release --locked -p mm-gpui\n"));
        let Some(build_idx) = build.filter(|&i| i > 0) else {
            out.push(Problem::new(
                ID,
                RELEASE_YML,
                format!("{name} does not build the program with the locked versions"),
            ));
            continue;
        };
        let tools = steps.iter().position(|s| {
            s.contains("cargo build --release --locked -p mm-ci\n")
                || s.contains("cargo build --profile ci-tool --locked -p mm-ci\n")
        });
        for token in ["stats-token", "uploader-token"] {
            let u = format!("run: gpui/target/release/mm-ci {token}\n");
            let w = format!("run: gpui/target/release/mm-ci.exe {token}\n");
            let cu = format!("run: gpui/target/ci-tool/mm-ci {token}\n");
            let cw = format!("run: gpui/target/ci-tool/mm-ci.exe {token}\n");
            let given = steps
                .iter()
                .position(|s| s.contains(&u) || s.contains(&w) || s.contains(&cu) || s.contains(&cw));
            if !matches!((tools, given), (Some(t), Some(g)) if t < g && g < build_idx) {
                out.push(Problem::new(
                    ID,
                    RELEASE_YML,
                    format!("{name} runs {token} after the build, or before mm-ci is built, or not at all"),
                ));
            }
        }
        // The stamp by which a new version builds the item builder's picks again.
        if !steps[build_idx].contains("MM_BUILD_SHA: ${{ github.sha }}") {
            out.push(Problem::new(
                ID,
                RELEASE_YML,
                format!("{name}: a new version would keep what the old one built (missing MM_BUILD_SHA)"),
            ));
        }
        let pu = format!("gpui/target/release/mm-ci {tool} --exe gpui/target/release/mm-gpui");
        let pw = format!("gpui/target/release/mm-ci.exe {tool} --exe gpui/target/release/mm-gpui");
        let pcu = format!("gpui/target/ci-tool/mm-ci {tool} --exe gpui/target/release/mm-gpui");
        let pcw = format!("gpui/target/ci-tool/mm-ci.exe {tool} --exe gpui/target/release/mm-gpui");
        match steps
            .iter()
            .position(|s| s.contains(&pu) || s.contains(&pw) || s.contains(&pcu) || s.contains(&pcw))
        {
            Some(pack_idx) if pack_idx > build_idx => {
                if !steps[pack_idx].contains(r#"--version "$TAG""#) {
                    out.push(Problem::new(
                        ID,
                        RELEASE_YML,
                        format!("{name} packs another version than the tag"),
                    ));
                }
                if !steps[pack_idx].contains("TAG: ${{ github.ref_name }}") {
                    out.push(Problem::new(
                        ID,
                        RELEASE_YML,
                        format!("{name} pack step does not pass TAG from github.ref_name"),
                    ));
                }
            }
            _ => out.push(Problem::new(
                ID,
                RELEASE_YML,
                format!("{name} does not pack what it built with {tool}"),
            )),
        }
    }
    out
}

/// A tag that is not the version in `package.json` stops every build before it starts.
///
/// The program says `package.json`'s version and the feeds say the tag's: a copy would be offered
/// the version it has already installed, again and again.
fn release_tag_matches_version(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/release-tag-matches-version";
    let text = match read_wf(repo, ID, "release.yml") {
        Ok(s) => s,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    for (name, _) in BUILDERS {
        let body = match require_job(&text, "release.yml", name, ID) {
            Ok(b) => b,
            Err(p) => {
                out.push(p);
                continue;
            }
        };
        let steps = steps_of(&body);
        let check = steps.iter().position(|s| {
            s.contains(r#"[ "$TAG" = "v$have" ]"#) && s.contains("jq -r .version package.json") && s.contains("exit 1")
        });
        if check != Some(1) {
            out.push(Problem::new(
                ID,
                RELEASE_YML,
                format!("{name} does not compare tag and package.json right after the checkout"),
            ));
        }
    }
    out
}

/// The release to update from is never the one that holds only the Mac files.
///
/// 2026-12-24: mac-v6.3.0 was the newest release, and the update rehearsal looked in it for a
/// Windows installer.
fn update_skips_mac_release(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/update-skips-mac-release";
    let mut out = Vec::new();
    for f in ["gpui.yml", "release.yml"] {
        let text = match read_wf(repo, ID, f) {
            Ok(s) => s,
            Err(p) => {
                out.push(p);
                continue;
            }
        };
        let picks: Vec<&str> = text
            .split('\n')
            .filter(|l| l.contains("last=$(gh release list"))
            .collect();
        if picks.len() != 1 {
            out.push(Problem::new(
                ID,
                wf_path(f),
                format!("expected 1 `last=$(gh release list` line, found {}", picks.len()),
            ));
        } else if !picks[0].contains(r#"startswith("v")"#) {
            out.push(Problem::new(
                ID,
                wf_path(f),
                "release list lookup does not filter for tags starting with \"v\"",
            ));
        }
    }
    out
}
