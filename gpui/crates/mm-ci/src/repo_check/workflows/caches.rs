//! Cache hygiene, release cleanliness, build parity and whole-program LTO rules.

use std::collections::BTreeSet;

use super::{
    all_steps, re, read_wf, release_jobs, require_job, steps_of, wf_path, workflow_files, RELEASE_YML, WF_DIR,
};
use crate::repo_check::{Problem, Repo, Rule};

pub fn rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "workflows/release-no-cache",
            run: release_no_cache,
        },
        Rule {
            id: "workflows/build-parity",
            run: build_parity,
        },
        Rule {
            id: "workflows/lto-only-in-release",
            run: lto_only_in_release,
        },
        Rule {
            id: "workflows/no-target-folder-cache",
            run: no_target_folder_cache,
        },
        Rule {
            id: "workflows/rust-cache-writers",
            run: rust_cache_writers,
        },
    ]
}

/// The release is built clean: no job of it takes anything from a cache.
///
/// A pull request can write a cache entry, and a program or a crate out of one would be signed and
/// attested as if this commit had made it. `setup-node`'s npm cache is one as well.
fn release_no_cache(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/release-no-cache";
    let (text, graph) = match release_jobs(repo, ID) {
        Ok(v) => v,
        Err(p) => return vec![p],
    };
    let mut out = Vec::new();
    if re!(r"(?m)actions/cache|rust-cache|^\s+cache:|restore-keys").is_match(&text) {
        out.push(Problem::new(
            ID,
            RELEASE_YML,
            "release.yml references a cache action or cache option",
        ));
    }
    if text.contains("gh run download") {
        out.push(Problem::new(ID, RELEASE_YML, "release.yml calls `gh run download`"));
    }
    // A file from another run is no better: only the publishing jobs and the try jobs take artifacts,
    // and only this run's.
    let downloaders: Vec<&str> = graph
        .jobs
        .iter()
        .filter(|(_, j)| j.body.contains("actions/download-artifact"))
        .map(|(n, _)| n.as_str())
        .collect();
    let expected_downloaders = [
        "draft",
        "checksums",
        "try-windows",
        "try-linux",
        "try-update",
        "publish",
        "macos-release",
        "mirror-update",
        "notify",
    ];
    if downloaders != expected_downloaders {
        out.push(Problem::new(
            ID,
            RELEASE_YML,
            format!("unexpected jobs using download-artifact: {downloaders:?} (expected {expected_downloaders:?})"),
        ));
    }
    let linux = "name: mm-ci-linux";
    let windows = "name: mm-ci-windows";
    let expected_takes: [(&str, &[&str]); 9] = [
        ("draft", &[linux, "pattern: release-*"]),
        ("macos-release", &["pattern: macos-image-*"]),
        ("checksums", &[linux]),
        ("try-windows", &[windows]),
        ("try-linux", &[linux]),
        ("try-update", &[windows]),
        ("publish", &[linux]),
        ("mirror-update", &[linux]),
        ("notify", &[linux]),
    ];
    let foreign = re!(r"run-id|github-token|repository:");
    for (name, wanted) in expected_takes {
        let Some(job) = graph.jobs.get(name) else {
            out.push(Problem::new(ID, RELEASE_YML, format!("missing job `{name}`")));
            continue;
        };
        let takes: Vec<String> = steps_of(&job.body)
            .into_iter()
            .filter(|s| s.contains("download-artifact"))
            .collect();
        if takes.len() != wanted.len() {
            out.push(Problem::new(
                ID,
                RELEASE_YML,
                format!("{name} takes {} artifact(s), expected {}", takes.len(), wanted.len()),
            ));
            continue;
        }
        for (step, want) in takes.iter().zip(wanted.iter()) {
            if !step.contains(&format!("{want}\n")) {
                out.push(Problem::new(
                    ID,
                    RELEASE_YML,
                    format!("{name} takes other files than {want}"),
                ));
            }
            if foreign.is_match(step) {
                out.push(Problem::new(
                    ID,
                    RELEASE_YML,
                    format!("{name} download-artifact specifies run-id, github-token or repository"),
                ));
            }
        }
    }
    out
}

/// The jobs that build the release and the ones that check a pull request build it the same way.
///
/// What the checks tried has to be what goes out: the C runtime inside the Windows exe, the oldest
/// glibc, the oldest macOS, and the same tools by the same hashes.
fn build_parity(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/build-parity";
    let release = match read_wf(repo, ID, "release.yml") {
        Ok(s) => s,
        Err(p) => return vec![p],
    };
    let gpui = match read_wf(repo, ID, "gpui.yml") {
        Ok(s) => s,
        Err(p) => return vec![p],
    };
    let macos = match read_wf(repo, ID, "macos.yml") {
        Ok(s) => s,
        Err(p) => return vec![p],
    };
    let checks = format!("{gpui}{macos}");
    let mut out = Vec::new();
    let pairs = [
        ("RUSTFLAGS", re!(r"RUSTFLAGS: (.+)")),
        ("APPIMAGETOOL_SHA256", re!(r"APPIMAGETOOL_SHA256: (.+)")),
        ("APPIMAGE_RUNTIME_SHA256", re!(r"APPIMAGE_RUNTIME_SHA256: (.+)")),
        ("MOLTENVK", re!(r"MOLTENVK: (.+)")),
        ("MOLTENVK_SHA256", re!(r"MOLTENVK_SHA256: (.+)")),
        ("MACOSX_DEPLOYMENT_TARGET", re!(r"MACOSX_DEPLOYMENT_TARGET: (.+)")),
    ];
    for (label, rx) in pairs {
        let a = rx.captures(&release).map(|c| c[1].to_string());
        let b = rx.captures(&checks).map(|c| c[1].to_string());
        match (a, b) {
            (None, _) => out.push(Problem::new(ID, RELEASE_YML, format!("release.yml has no {label}"))),
            (Some(av), bv) if bv.as_deref() != Some(av.as_str()) => out.push(Problem::new(
                ID,
                RELEASE_YML,
                format!("{label} differs between release.yml ({av}) and checks ({bv:?})"),
            )),
            _ => {}
        }
    }
    // MoltenVK starts on macOS 12, so nothing is built for an older one.
    let combined = format!("{release}{checks}");
    let targets: BTreeSet<String> = re!(r"MACOSX_DEPLOYMENT_TARGET: (.+)")
        .captures_iter(&combined)
        .map(|c| c[1].to_string())
        .collect();
    if targets.len() != 1 || !targets.contains("'12.0'") {
        out.push(Problem::new(
            ID,
            RELEASE_YML,
            format!("expected MACOSX_DEPLOYMENT_TARGET to be only '12.0', found {targets:?}"),
        ));
    }
    for (file, text) in [("release.yml", &release), ("gpui.yml", &gpui)] {
        match require_job(text, file, "linux", ID) {
            Ok(body) => {
                if !body.contains("runs-on: ubuntu-22.04\n") {
                    out.push(Problem::new(
                        ID,
                        wf_path(file),
                        "linux build job does not run on ubuntu-22.04",
                    ));
                }
            }
            Err(p) => out.push(p),
        }
    }
    out
}

/// The checks leave the whole-program pass out, and only the release has it.
///
/// It was most of every build. The same two settings everywhere, or `mm-ci` under one key in the
/// cache would be two different programs.
fn lto_only_in_release(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/lto-only-in-release";
    let files = match workflow_files(repo, ID) {
        Ok(f) => f,
        Err(p) => return vec![p],
    };
    let builds_re = re!(r"cargo (?:build|test|clippy)\b");
    let lto_re = re!(r"CARGO_PROFILE_RELEASE_LTO: (.+)");
    let cgu_re = re!(r"CARGO_PROFILE_RELEASE_CODEGEN_UNITS: (.+)");
    let key_re = re!(r"key: (mm-ci-[^\n]+)");
    let mut out = Vec::new();
    let mut seen = 0usize;
    let mut keys: Vec<(String, String)> = Vec::new();

    for f in files {
        let text = match read_wf(repo, ID, &f) {
            Ok(s) => s,
            Err(p) => {
                out.push(p);
                continue;
            }
        };
        for cap in key_re.captures_iter(&text) {
            keys.push((f.clone(), cap[1].to_string()));
        }
        if !builds_re.is_match(&text) {
            continue;
        }
        seen += 1;
        let off = lto_re.captures(&text).is_some_and(|c| &c[1] == "'off'")
            && cgu_re.captures(&text).is_some_and(|c| &c[1] == "'16'");
        if off != (f != "release.yml") {
            out.push(Problem::new(
                ID,
                wf_path(&f),
                if f == "release.yml" {
                    "release.yml disables release LTO"
                } else {
                    "check workflow does not disable release LTO (CARGO_PROFILE_RELEASE_LTO='off', CODEGEN_UNITS='16')"
                },
            ));
        }
    }
    if seen < 7 {
        out.push(Problem::new(
            ID,
            WF_DIR,
            format!("only {seen} workflows build Rust (expected at least 7)"),
        ));
    }
    match read_wf(repo, ID, "release.yml") {
        Ok(rel) => {
            if rel.contains("CARGO_PROFILE") {
                out.push(Problem::new(
                    ID,
                    RELEASE_YML,
                    "release.yml sets a CARGO_PROFILE override",
                ));
            }
        }
        Err(p) => out.push(p),
    }
    match repo.read_lf("gpui/Cargo.toml") {
        Ok(toml) => {
            if !re!(r#"\[profile\.release\]\ncodegen-units = 16\nlto = "thin"\n"#).is_match(&toml) {
                out.push(Problem::new(
                    ID,
                    "gpui/Cargo.toml",
                    "missing `[profile.release]` with codegen-units = 16 and lto = \"thin\"",
                ));
            }
        }
        Err(e) => out.push(Problem::new(ID, "gpui/Cargo.toml", e)),
    }
    if keys.len() < 5 {
        out.push(Problem::new(
            ID,
            WF_DIR,
            format!("mm-ci is kept in only {} places (expected at least 5)", keys.len()),
        ));
    }
    // Every workflow hashes the exact same inputs for mm-ci; gpui.yml and macos.yml include the
    // image/arch, and the judges of a pull request check out the default branch into judge/.
    let mut hashes = BTreeSet::new();
    let mut generic = BTreeSet::new();
    for (f, key) in &keys {
        let Some(at) = key.find("${{ hashFiles(") else {
            out.push(Problem::new(
                ID,
                wf_path(f),
                format!("mm-ci cache key has no hashFiles(...): {key}"),
            ));
            continue;
        };
        hashes.insert(key[at..].replace("'judge/", "'"));
        if f != "gpui.yml" && f != "macos.yml" && !key.starts_with("mm-ci-judge-") {
            generic.insert(key.clone());
        }
    }
    if hashes.len() != 1 {
        out.push(Problem::new(
            ID,
            WF_DIR,
            format!("mm-ci is hashed over different inputs across workflows: {hashes:?}"),
        ));
    }
    if generic.len() != 1 {
        out.push(Problem::new(
            ID,
            WF_DIR,
            format!("mm-ci is kept under different generic keys ({generic:?}) and built once for each"),
        ));
    }
    out
}

/// No workflow keeps a whole `target` folder: the cache has 10 GB for everything.
fn no_target_folder_cache(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/no-target-folder-cache";
    let files = match workflow_files(repo, ID) {
        Ok(f) => f,
        Err(p) => return vec![p],
    };
    let path_re = re!(r"(?m)^\s+(?:path: )?(\S*target\S*)$");
    let ok_re = re!(r"^(?:judge/)?gpui/target/(?:release/mm-(?:gpui|ci)(?:\.exe)?|(?:tests|clippy)-passed)$");
    let mut out = Vec::new();
    let mut seen = 0usize;
    for f in files {
        let text = match read_wf(repo, ID, &f) {
            Ok(s) => s,
            Err(p) => {
                out.push(p);
                continue;
            }
        };
        for step in all_steps(&text)
            .into_iter()
            .filter(|s| s.contains("uses: actions/cache"))
        {
            for cap in path_re.captures_iter(&step) {
                seen += 1;
                let p = &cap[1];
                if !ok_re.is_match(p) {
                    out.push(Problem::new(
                        ID,
                        wf_path(&f),
                        format!("caches disallowed target path: {p}"),
                    ));
                }
            }
        }
    }
    if seen == 0 {
        out.push(Problem::new(
            ID,
            WF_DIR,
            "no actions/cache step referencing target/ was found",
        ));
    }
    out
}

/// Only `main` writes the cache of built crates, and every check reads the one of its system.
///
/// What a pull request built must not reach another one, and ten copies of the crates would push
/// everything else out of the 10 GB. A key nobody writes would build them all again, in silence.
fn rust_cache_writers(repo: &dyn Repo) -> Vec<Problem> {
    const ID: &str = "workflows/rust-cache-writers";
    let files = match workflow_files(repo, ID) {
        Ok(f) => f,
        Err(p) => return vec![p],
    };
    let key_re = re!(r"shared-key: (\S+)");
    let save_re = re!(r"save-if: '(\w+)'");
    let mut out = Vec::new();
    let mut written_files: Vec<String> = Vec::new();
    let mut written_keys: BTreeSet<String> = BTreeSet::new();
    let mut readers: Vec<(String, String)> = Vec::new();

    for f in files {
        let text = match read_wf(repo, ID, &f) {
            Ok(s) => s,
            Err(p) => {
                out.push(p);
                continue;
            }
        };
        for step in all_steps(&text)
            .into_iter()
            .filter(|s| s.contains("uses: Swatinem/rust-cache@"))
        {
            let Some(kcap) = key_re.captures(&step) else {
                out.push(Problem::new(
                    ID,
                    wf_path(&f),
                    "Swatinem/rust-cache step has no shared-key",
                ));
                continue;
            };
            let Some(scap) = save_re.captures(&step) else {
                out.push(Problem::new(ID, wf_path(&f), "Swatinem/rust-cache step has no save-if"));
                continue;
            };
            let key = kcap[1].to_string();
            match &scap[1] {
                "true" => {
                    written_files.push(f.clone());
                    written_keys.insert(key);
                }
                "false" => readers.push((f.clone(), key)),
                other => out.push(Problem::new(
                    ID,
                    wf_path(&f),
                    format!("Swatinem/rust-cache has unexpected save-if: '{other}'"),
                )),
            }
        }
    }
    if written_files != ["main-cache.yml", "main-cache.yml"] {
        out.push(Problem::new(
            ID,
            WF_DIR,
            format!("expected only main-cache.yml (2 jobs) to write rust-cache, found {written_files:?}"),
        ));
    }
    if readers.len() < 5 {
        out.push(Problem::new(
            ID,
            WF_DIR,
            format!("only {} jobs read rust-cache (expected at least 5)", readers.len()),
        ));
    }
    for (f, key) in &readers {
        if !written_keys.contains(key) {
            out.push(Problem::new(
                ID,
                wf_path(f),
                format!("reads rust-cache shared-key `{key}` which no writer produces"),
            ));
        }
    }
    // The flags are part of the cache's key, so each Windows job has to have the same ones.
    let flags_re = re!(r"\n    env:\n(?:      #[^\n]*\n)*      RUSTFLAGS: -C target-feature=\+crt-static\n");
    for (file, job) in [
        ("main-cache.yml", "windows"),
        ("gpui.yml", "windows"),
        ("rust.yml", "windows-tests"),
    ] {
        match read_wf(repo, ID, file) {
            Ok(text) => match require_job(&text, file, job, ID) {
                Ok(body) => {
                    if !flags_re.is_match(&body) {
                        out.push(Problem::new(
                            ID,
                            wf_path(file),
                            format!("{job} does not set RUSTFLAGS: -C target-feature=+crt-static"),
                        ));
                    }
                }
                Err(p) => out.push(p),
            },
            Err(p) => out.push(p),
        }
    }
    out
}
