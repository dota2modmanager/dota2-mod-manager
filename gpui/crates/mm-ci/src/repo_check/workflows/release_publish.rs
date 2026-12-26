//! Release draft, attestation, try jobs, required assets and beta channel rules.

use std::collections::BTreeSet;

use super::{re, read_wf, release_jobs, require_job, RELEASE_YML};
use crate::release::state::{required_assets, MAC};
use crate::repo_check::{Problem, Repo, Rule};

pub fn rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "workflows/release-draft-before-publish",
            run: release_draft_before_publish,
        },
        Rule {
            id: "workflows/release-required-assets",
            run: release_required_assets,
        },
        Rule {
            id: "workflows/release-beta-prerelease",
            run: release_beta_prerelease,
        },
        Rule {
            id: "workflows/release-beta-feed",
            run: release_beta_feed,
        },
    ]
}

/// `release.yml` shows a release to nobody until both builds on it installed a mod.
///
/// Until 2026-09-15 the release was public the moment it was created, and the update file, the
/// mirror and the Discord post followed before anything had started the build that was going out.
/// A draft is invisible to `/releases/latest`, so no installed copy can update to it.
fn release_draft_before_publish(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/release-draft-before-publish";
    let (text, graph) = match release_jobs(repo, ID) {
        Ok(v) => v,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    let get = |name: &str, out: &mut Vec<Problem>| -> Option<&super::JobEntry> {
        match graph.jobs.get(name) {
            Some(j) => Some(j),
            None => {
                out.push(Problem::new(
                    ID,
                    RELEASE_YML,
                    format!("release.yml has no `{name}` job"),
                ));
                None
            }
        }
    };

    if let Some(draft) = get("draft", &mut out) {
        if !re!(r"gh release create[^\n]*--draft").is_match(&draft.body) {
            out.push(Problem::new(
                ID,
                RELEASE_YML,
                "the draft job opens the release in public instead of as a draft",
            ));
        }
    }
    // One job makes the release and every other only uploads into it: two made one each on 2.2.0.
    // The Mac images are a release of their own, after it and never the latest.
    let creates_other: usize = graph
        .jobs
        .iter()
        .filter(|(n, _)| n.as_str() != "macos-release")
        .map(|(_, j)| j.body.matches("gh release create").count())
        .sum();
    if creates_other != 1 {
        out.push(Problem::new(
            ID,
            RELEASE_YML,
            format!("expected exactly 1 `gh release create` outside macos-release, found {creates_other}"),
        ));
    }
    if let Some(mac) = get("macos-release", &mut out) {
        if !re!(r#"gh release create "mac-\$TAG"[\s\S]*--verify-tag[\s\S]*--latest=false"#).is_match(&mac.body) {
            out.push(Problem::new(
                ID,
                RELEASE_YML,
                "macos-release must create mac-$TAG with --verify-tag and --latest=false",
            ));
        }
        for n in ["publish", "macos"] {
            if !mac.needs.iter().any(|x| x == n) {
                out.push(Problem::new(
                    ID,
                    RELEASE_YML,
                    format!("the Mac images do not wait for {n}"),
                ));
            }
        }
        if !mac.body.contains("subject-checksums: dist/SHA256SUMS") {
            out.push(Problem::new(
                ID,
                RELEASE_YML,
                "macos-release does not attest dist/SHA256SUMS",
            ));
        }
    }
    if re!(r"electron-builder|--publish").is_match(&text) {
        out.push(Problem::new(
            ID,
            RELEASE_YML,
            "something builds or publishes outside the steps checked here",
        ));
    }
    // Every file is fingerprinted and signed for before anything tries it (2026-09-16).
    if let Some(checksums) = get("checksums", &mut out) {
        if !checksums.needs.iter().any(|x| x == "draft") {
            out.push(Problem::new(
                ID,
                RELEASE_YML,
                "checksums does not wait for the draft and its files",
            ));
        }
        if !checksums.body.contains("id-token: write") {
            out.push(Problem::new(
                ID,
                RELEASE_YML,
                "checksums cannot sign without id-token: write",
            ));
        }
        if !checksums.body.contains("attestations: write") {
            out.push(Problem::new(
                ID,
                RELEASE_YML,
                "checksums cannot store an attestation without attestations: write",
            ));
        }
        if !re!(r"actions/attest-build-provenance@[0-9a-f]{40}[^\n]*\n\s+with:\n\s+subject-checksums: SHA256SUMS")
            .is_match(&checksums.body)
        {
            out.push(Problem::new(
                ID,
                RELEASE_YML,
                "the provenance attestation does not cover every file in SHA256SUMS",
            ));
        }
        if !re!(r"gh release upload[^\n]*SHA256SUMS[^\n]*SHA256SUMS\.intoto\.jsonl").is_match(&checksums.body) {
            out.push(Problem::new(
                ID,
                RELEASE_YML,
                "SHA256SUMS and its signed bundle do not go on the release",
            ));
        }
    }
    for name in ["try-windows", "try-linux", "try-update"] {
        if let Some(job) = get(name, &mut out) {
            if !re!(r"mm-ci(?:\.exe)? e2e --app ").is_match(&job.body) {
                out.push(Problem::new(
                    ID,
                    RELEASE_YML,
                    format!("{name} does not click through the build it downloaded"),
                ));
            }
            if !job.needs.iter().any(|x| x == "checksums") {
                out.push(Problem::new(
                    ID,
                    RELEASE_YML,
                    format!("{name} can try a file before it was fingerprinted"),
                ));
            }
            if !job.body.contains("not the one SHA256SUMS lists") {
                out.push(Problem::new(
                    ID,
                    RELEASE_YML,
                    format!("{name} does not check its download against SHA256SUMS"),
                ));
            }
        }
    }
    if let Some(try_update) = graph.jobs.get("try-update") {
        // The update is tried from the last release a person could have, and with the draft's own installer.
        if !try_update.body.contains("--exclude-drafts --exclude-pre-releases") {
            out.push(Problem::new(
                ID,
                RELEASE_YML,
                "try-update could update from a draft or a beta",
            ));
        }
        if !try_update
            .body
            .contains(r#"mm-ci.exe e2e --app "$env:APP" --upgrade setup.exe"#)
        {
            out.push(Problem::new(ID, RELEASE_YML, "try-update does not run the upgrade"));
        }
    }
    if let Some(publish) = get("publish", &mut out) {
        for n in ["gate", "draft", "checksums", "try-windows", "try-linux", "try-update"] {
            if !publish.needs.iter().any(|x| x == n) {
                out.push(Problem::new(ID, RELEASE_YML, format!("publish does not wait for {n}")));
            }
        }
        if !publish.body.contains("-F draft=false") {
            out.push(Problem::new(
                ID,
                RELEASE_YML,
                "the publish job does not take the release out of draft",
            ));
        }
    }
    for n in ["mirror-update", "notify"] {
        if let Some(job) = get(n, &mut out) {
            if !job.needs.iter().any(|x| x == "publish") {
                out.push(Problem::new(
                    ID,
                    RELEASE_YML,
                    format!("{n} can run before the release is public"),
                ));
            }
        }
    }
    // The API call, not the words: comments and error messages above publish name the endpoint on purpose.
    if let Some((before_publish, _)) = text.split_once("\n  publish:\n") {
        if before_publish.contains("repos/$REPO/releases/latest") {
            out.push(Problem::new(
                ID,
                RELEASE_YML,
                "a job before publish asks /releases/latest, which cannot show a draft",
            ));
        }
    }
    out
}

/// Every file a release must carry is put on the draft by some job.
fn release_required_assets(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/release-required-assets";
    let required = required_assets();
    if required.len() < 19 || MAC.len() != 2 {
        return vec![Problem::new(
            ID,
            "gpui/crates/mm-ci/src/release/state.rs",
            "release::state returned an unexpected asset list",
        )];
    }
    let text = match read_wf(repo, ID, "release.yml") {
        Ok(s) => s,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    let extract_list = |name: &str| -> Result<Vec<String>, Problem> {
        let marker = format!("\n      {name}: >-\n");
        let Some((_, after)) = text.split_once(&marker) else {
            return Err(Problem::new(ID, RELEASE_YML, format!("missing `{name}: >-` list")));
        };
        let mut items = Vec::new();
        for line in after.lines() {
            if let Some(rest) = line.strip_prefix("        ") {
                items.extend(rest.split_whitespace().map(String::from));
            } else {
                break;
            }
        }
        if items.is_empty() {
            return Err(Problem::new(ID, RELEASE_YML, format!("`{name}: >-` list is empty")));
        }
        Ok(items)
    };
    let files = match extract_list("FILES") {
        Ok(v) => v,
        Err(p) => return vec![p],
    };
    let signed = match extract_list("SIGNED") {
        Ok(v) => v,
        Err(p) => return vec![p],
    };

    let mut uploads = String::new();
    for m in re!(r"gh release upload(?:[^\n]*\\\n)*[^\n]*").find_iter(&text) {
        uploads.push_str(m.as_str());
        uploads.push('\n');
    }
    // The draft job uploads $FILES, and a .sig for each of $SIGNED.
    uploads.push_str(&files.join(" "));
    uploads.push(' ');
    for s in &signed {
        uploads.push_str(s);
        uploads.push_str(".sig ");
    }

    // Each of them is made by a build, and kept for the draft.
    let mut kept: Vec<String> = Vec::new();
    for cap in re!(r"(?m)^ {12}dist/(\S.*)$").captures_iter(&text) {
        let item = cap[1].trim();
        if item.contains("matrix.arch") {
            for arch in ["arm64", "x64"] {
                kept.push(item.replace("${{ matrix.arch }}", arch));
            }
        } else {
            kept.push(item.to_string());
        }
    }
    let mut kept_sorted = kept.clone();
    kept_sorted.sort();
    let mut want_kept: Vec<String> = files
        .iter()
        .cloned()
        .chain(MAC.iter().map(|s| (*s).to_string()))
        .collect();
    want_kept.sort();
    if kept_sorted != want_kept {
        out.push(Problem::new(
            ID,
            RELEASE_YML,
            format!("uploaded dist/* artifacts {kept_sorted:?} do not match FILES + MAC {want_kept:?}"),
        ));
    }
    match require_job(&text, "release.yml", "macos-release", ID) {
        Ok(mac_job) => {
            for n in MAC {
                if !mac_job.contains(n) {
                    out.push(Problem::new(
                        ID,
                        RELEASE_YML,
                        format!("macos-release does not mention {n}"),
                    ));
                }
            }
        }
        Err(p) => out.push(p),
    }
    for s in &signed {
        if !kept.contains(s) {
            out.push(Problem::new(
                ID,
                RELEASE_YML,
                format!("SIGNED lists {s}, which no build artifact keeps"),
            ));
        }
    }
    let words: BTreeSet<&str> = uploads
        .split(|c: char| c.is_whitespace() || c == '/')
        .filter(|s| !s.is_empty())
        .collect();
    let missing: Vec<&str> = required.into_iter().filter(|n| !words.contains(n)).collect();
    if !missing.is_empty() {
        out.push(Problem::new(
            ID,
            RELEASE_YML,
            format!("no step uploads: {}", missing.join(", ")),
        ));
    }
    out
}

/// A beta tag is published as a prerelease, and never as the latest release.
///
/// Everybody on the stable channel follows `/releases/latest`. A beta that took that endpoint
/// would be handed to every installed copy, which is the opposite of a beta.
fn release_beta_prerelease(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/release-beta-prerelease";
    let yml = match read_wf(repo, ID, "release.yml") {
        Ok(s) => s,
        Err(p) => return vec![p],
    };
    let checks = [
        (
            "*-beta.*) echo 'beta=true'",
            "nothing decides what a beta tag looks like",
        ),
        (
            "-F prerelease=true -f make_latest=false",
            "a beta is published like a release",
        ),
        (
            "mm-ci release-state missing",
            "the files are not checked against the one list mm-ci release-state keeps",
        ),
        (
            "is a beta - installed copies follow that endpoint",
            "nothing checks that the stable endpoint was left alone",
        ),
    ];
    let mut out = Vec::new();
    for (needle, msg) in checks {
        if !yml.contains(needle) {
            out.push(Problem::new(ID, RELEASE_YML, msg));
        }
    }
    out
}

/// The beta feed goes on the draft, fingerprinted with everything else, for a beta and a release alike.
///
/// The packing scripts write `latest.yml` and `latest-linux.yml` whatever the version says, and a
/// tester reads `beta.yml`. Until 2026-09-26 the copy was made after publishing: v2.8.0-beta.1
/// came out without it, and on 2.7.1 the job making it was skipped. A published release is
/// immutable and cannot gain a file, so the copy is made on the draft, before SHA256SUMS, and
/// uploaded with it.
fn release_beta_feed(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/release-beta-feed";
    let (_, graph) = match release_jobs(repo, ID) {
        Ok(v) => v,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    if graph.jobs.contains_key("beta-feed") {
        out.push(Problem::new(
            ID,
            RELEASE_YML,
            "a job still adds the beta feed after publishing",
        ));
    }
    let Some(checksums) = graph.jobs.get("checksums") else {
        return vec![Problem::new(ID, RELEASE_YML, "release.yml has no checksums job")];
    };
    let body = &checksums.body;
    let dl = body.find("- name: Download every file on the draft");
    let copy = body.find("- name: Give the beta channel its feed");
    let sbom = body.find("- name: Write the SBOM");
    let sums = body.find("- name: Write SHA256SUMS");
    match (dl, copy, sbom, sums) {
        (Some(d), Some(c), Some(s), Some(w)) if d < c && c < s && c < w => {
            let step = &body[c..s];
            if step.contains("if: ") {
                out.push(Problem::new(
                    ID,
                    RELEASE_YML,
                    "only one kind of release gets the beta feed",
                ));
            }
            if !step.contains("cp release/latest.yml release/beta.yml") {
                out.push(Problem::new(ID, RELEASE_YML, "beta.yml is not copied from latest.yml"));
            }
            if !step.contains("cp release/latest-linux.yml release/beta-linux.yml") {
                out.push(Problem::new(
                    ID,
                    RELEASE_YML,
                    "Linux testers would be offered nothing (missing beta-linux.yml copy)",
                ));
            }
        }
        _ => out.push(Problem::new(
            ID,
            RELEASE_YML,
            "the beta feed step is missing or out of order relative to download, SBOM and SHA256SUMS",
        )),
    }
    if !re!(r"gh release upload[^\n]*SHA256SUMS[\s\S]{0,200}release/beta\.yml release/beta-linux\.yml").is_match(body) {
        out.push(Problem::new(
            ID,
            RELEASE_YML,
            "the beta feed is made and never uploaded",
        ));
    }
    out
}
