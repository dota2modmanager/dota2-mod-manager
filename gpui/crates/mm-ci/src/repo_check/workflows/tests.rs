//! Unit tests for every workflow rule: verifies the untouched repository passes all 53 rules,
//! every single rule goes red on a targeted one-line mutation of a real file, missing jobs fail
//! rather than pass silently, and `yaml_shape_problems` catches the 2026-09-26 printf break.

use std::collections::{BTreeMap, BTreeSet};

use super::{rules, yaml_shape_problems};
use crate::repo::repo_root;
use crate::repo_check::{DirEntry, FsRepo, Problem, Repo};

struct PatchedRepo {
    base: FsRepo,
    overrides: BTreeMap<String, Vec<u8>>,
    removed: BTreeSet<String>,
}

impl PatchedRepo {
    fn new(base: FsRepo) -> Self {
        Self {
            base,
            overrides: BTreeMap::new(),
            removed: BTreeSet::new(),
        }
    }

    fn set_text(&mut self, rel: &str, text: String) {
        let key = rel.trim_start_matches('/').replace('\\', "/");
        self.removed.remove(&key);
        self.overrides.insert(key, text.into_bytes());
    }

    fn remove(&mut self, rel: &str) {
        let key = rel.trim_start_matches('/').replace('\\', "/");
        self.overrides.remove(&key);
        self.removed.insert(key);
    }
}

impl Repo for PatchedRepo {
    fn read_bytes(&self, rel: &str) -> Result<Vec<u8>, String> {
        let key = rel.trim_start_matches('/').replace('\\', "/");
        if self.removed.contains(&key) {
            return Err(format!("{key}: removed in test"));
        }
        if let Some(bytes) = self.overrides.get(&key) {
            return Ok(bytes.clone());
        }
        self.base.read_bytes(&key)
    }

    fn exists(&self, rel: &str) -> bool {
        let key = rel.trim_start_matches('/').replace('\\', "/");
        !self.removed.contains(&key) && (self.overrides.contains_key(&key) || self.base.exists(&key))
    }

    fn list_dir(&self, rel: &str) -> Result<Vec<DirEntry>, String> {
        let dir = rel.trim_matches('/').replace('\\', "/");
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        let mut entries = self.base.list_dir(&dir)?;
        entries.retain(|e| !self.removed.contains(&format!("{prefix}{}", e.name)));
        for key in self.overrides.keys() {
            if let Some(rest) = key.strip_prefix(&prefix) {
                if !rest.contains('/') && !entries.iter().any(|e| e.name == rest) {
                    entries.push(DirEntry {
                        name: rest.to_string(),
                        is_dir: false,
                    });
                }
            }
        }
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(entries)
    }

    fn tracked_files(&self) -> Result<Vec<String>, String> {
        let mut files: BTreeSet<String> = self.base.tracked_files()?.into_iter().collect();
        for r in &self.removed {
            files.remove(r);
        }
        for k in self.overrides.keys() {
            files.insert(k.clone());
        }
        Ok(files.into_iter().collect())
    }

    fn today_ymd(&self) -> String {
        self.base.today_ymd()
    }
}

type RuleFn = fn(&dyn Repo) -> Vec<Problem>;

fn real_repo() -> FsRepo {
    FsRepo::new(repo_root().expect("repository root"))
}

// (rule_id, relative_file, from_literal, to_replacement)
#[rustfmt::skip]
const MUTATIONS: &[(&str, &str, &str, &str)] = &[
    // permissions.rs & secrets.rs
    ("workflows/pinned-actions", ".github/workflows/test.yml",
     "uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7", "uses: actions/checkout@v7"),
    ("workflows/top-level-permissions", ".github/workflows/test.yml",
     "permissions:\n  contents: read", "# permissions removed"),
    ("workflows/no-workflow-write", ".github/workflows/test.yml",
     "permissions:\n  contents: read", "permissions:\n  contents: write"),
    ("workflows/secrets-registry", ".github/workflows/radar.yml",
     "VIRUSTOTAL_API_KEY: ${{ secrets.VIRUSTOTAL_API_KEY }}",
     "VIRUSTOTAL_API_KEY: ${{ secrets.UNLISTED_XYZ }}"),
    ("workflows/secrets-in-radar", ".github/workflows/radar.yml",
     "          VIRUSTOTAL_API_KEY: ${{ secrets.VIRUSTOTAL_API_KEY }}\n", ""),
    ("workflows/secrets-metadata", ".github/credentials.json",
     "\"kind\": \"api-key\"", "\"kind\": \"personal-access-token\""),
    ("workflows/gh-repo-without-checkout", ".github/workflows/release.yml",
     "gh workflow run virustotal.yml --repo \"$REPO\" -f tag=\"$TAG\"",
     "gh workflow run virustotal.yml -f tag=\"$TAG\""),
    ("workflows/valid-yaml", ".github/workflows/pages.yml",
     "      - name: Publish the signpost", "not valid yaml line without colon"),
    ("workflows/pr-judges", ".github/workflows/cla.yml",
     "uses: actions/cache/restore@55cc8345863c7cc4c66a329aec7e433d2d1c52a9 # v6",
     "uses: actions/cache@55cc8345863c7cc4c66a329aec7e433d2d1c52a9 # v6"),
    // release_gate.rs, release_build.rs & release_publish.rs
    ("workflows/release-signing-policy", ".github/workflows/release.yml",
     "{ echo; echo '[Code signing policy](https://dota2modmanager.com/code-signing/)'; } >> notes.md",
     "# omitted"),
    ("workflows/release-gate-first", ".github/workflows/release.yml",
     "run: gpui/target/ci-tool/mm-ci release-gate \"$GITHUB_SHA\"", "run: echo skipping gate"),
    // the condition that stopped 6.11.1 at its draft
    ("workflows/release-gate-first", ".github/workflows/release.yml",
     "      always() &&\n      startsWith(github.ref, 'refs/tags/') &&\n      needs.draft.result == 'success'\n",
     "      startsWith(github.ref, 'refs/tags/')\n"),
    ("workflows/release-no-shadowed-checks", ".github/workflows/release.yml",
     "    name: Build for Windows", "    name: windows"),
    ("workflows/release-single-signer", ".github/workflows/release.yml",
     "    needs: [gate, passed, rust, program, windows, linux]", "    needs: [gate, windows, linux]"),
    ("workflows/release-draft-before-publish", ".github/workflows/release.yml",
     "gh release create \"$TAG\" --repo \"$REPO\" --title \"${TAG#v}\" --notes-file notes.md --draft $EXTRA",
     "gh release create \"$TAG\" --repo \"$REPO\" --title \"${TAG#v}\" --notes-file notes.md $EXTRA"),
    ("workflows/release-runs-night-checks", ".github/workflows/release.yml",
     "    uses: ./.github/workflows/rust.yml", "    uses: ./.github/workflows/other.yml"),
    ("workflows/release-tokens-and-pack", ".github/workflows/release.yml",
     "run: gpui/target/release/mm-ci.exe stats-token", "run: echo no token"),
    ("workflows/release-tag-matches-version", ".github/workflows/release.yml",
     "[ \"$TAG\" = \"v$have\" ] || { echo \"::error::the tag is $TAG and package.json says $have\"; exit 1; }",
     "echo skipping tag check"),
    ("workflows/release-required-assets", ".github/workflows/release.yml",
     "        Dota-2-Mod-Manager-Setup.exe Dota-2-Mod-Manager-Portable.exe latest.yml portable.yml",
     "        Dota-2-Mod-Manager-Setup.exe latest.yml portable.yml"),
    ("workflows/release-beta-prerelease", ".github/workflows/release.yml",
     "-F draft=false -F prerelease=true -f make_latest=false", "-F draft=false -f make_latest=true"),
    ("workflows/release-beta-feed", ".github/workflows/release.yml",
     "          cp release/latest-linux.yml release/beta-linux.yml", "          # beta-linux.yml omitted"),
    ("workflows/update-skips-mac-release", ".github/workflows/gpui.yml",
     "select(startswith(\"v\"))", "select(true)"),
    // release_after.rs
    ("workflows/release-mirror-and-notify", ".github/workflows/release.yml",
     "run: gpui/target/release/mm-ci r2-release --current", "run: gpui/target/release/mm-ci r2-release"),
    ("workflows/releasing-doc-jobs", "RELEASING.md", "`antivirus`", "antivirus"),
    ("workflows/release-antivirus-dispatch", ".github/workflows/release.yml",
     "gh workflow run virustotal.yml --repo \"$REPO\" -f tag=\"$TAG\"", "echo no antivirus dispatch"),
    ("workflows/release-immutable", ".github/workflows/release.yml",
     "echo \"posted $TAG to Discord\"", "gh release upload \"$TAG\" extra.txt --repo \"$REPO\""),
    ("workflows/release-after-independent", ".github/workflows/release.yml",
     "if: always() && needs.publish.result == 'success' && needs.gate.outputs.beta != 'true'",
     "if: needs.gate.outputs.beta != 'true'"),
    ("workflows/discord-curl-retries", ".github/workflows/release.yml",
     "curl --fail-with-body --silent --show-error --retry 4 --retry-all-errors --retry-delay 15 \\",
     "curl --silent --show-error \\"),
    ("workflows/release-gate-preflight", ".github/workflows/release.yml",
     "          DISCORD_WEBHOOK_URL: ${{ secrets.DISCORD_WEBHOOK_URL }}\n", ""),
    ("workflows/release-watch-repair", ".github/workflows/release-watch.yml",
     "run: gpui/target/release/mm-ci release-watch --repair", "run: gpui/target/release/mm-ci release-watch"),
    // checks.rs & ci_tools.rs
    ("workflows/required-in-merge-queue", ".github/workflows/test.yml", "  merge_group:\n", ""),
    ("workflows/gpui-always-starts", ".github/workflows/gpui.yml",
     "  pull_request:\n", "  pull_request:\n    paths: ['gpui/**']\n"),
    ("workflows/no-push-duplicate-of-queue", ".github/workflows/test.yml",
     "  merge_group:\n", "  merge_group:\n  push:\n"),
    ("workflows/required-fails-on-build-fail", ".github/workflows/gpui.yml",
     "    if: always()\n",
     "    if: needs.scope.outputs.here == 'true'\n"),
    ("workflows/gpui-scope-rules", ".github/workflows/gpui.yml",
     "installs=true here=true record=\n", "installs=false here=false record=\n"),
    ("workflows/gpui-e2e-and-crash", ".github/workflows/gpui.yml",
     "if grep -n \"panicked at\" shots/linux.log; then", "if false; then"),
    ("workflows/rust-tests-and-clippy", ".github/workflows/rust.yml",
     "echo \"$GITHUB_SHA\" > target/clippy-passed", "echo done"),
    ("workflows/dependabot-auto-merge", ".github/workflows/dependency-updates.yml",
     "run: gh pr merge --auto --squash \"$PR\"", "run: gh pr merge --admin --squash \"$PR\""),
    ("workflows/required-checks-exist", ".github/required-checks.json", "\"windows\",", "\"windows-renamed\","),
    ("workflows/ci-matches-verify", ".github/workflows/test.yml",
     "      - name: Run repository checks\n        run: npm run repo-check\n", ""),
    ("workflows/actionlint-pinned", ".github/workflows/test.yml",
     "echo \"${ACTIONLINT_SHA256}  actionlint.tar.gz\" | sha256sum -c -", "echo skipping checksum"),
    ("workflows/codeql-and-cargo-dependabot", ".github/dependabot.yml",
     "    versioning-strategy: lockfile-only\n", ""),
    ("workflows/codeql-no-cancel-main", ".github/workflows/codeql.yml",
     "  cancel-in-progress: ${{ github.event_name == 'pull_request' }}", "  cancel-in-progress: true"),
    // caches.rs
    ("workflows/release-no-cache", ".github/workflows/release.yml",
     "      - name: Build mm-ci",
     "      - uses: actions/cache@55cc8345863c7cc4c66a329aec7e433d2d1c52a9 # v6\n      - name: Build mm-ci"),
    ("workflows/build-parity", ".github/workflows/gpui.yml",
     "    runs-on: ubuntu-22.04\n", "    runs-on: ubuntu-24.04\n"),
    ("workflows/lto-only-in-release", ".github/workflows/test.yml",
     "  CARGO_PROFILE_RELEASE_LTO: 'off'\n", "  CARGO_PROFILE_RELEASE_LTO: 'thin'\n"),
    ("workflows/no-target-folder-cache", ".github/workflows/test.yml",
     "          path: gpui/target/release/mm-ci\n", "          path: gpui/target\n"),
    ("workflows/rust-cache-writers", ".github/workflows/gpui.yml",
     "          save-if: 'false'\n", "          save-if: 'true'\n"),
    // site_data.rs
    ("workflows/webkit-dpkg-lock", ".github/workflows/site.yml",
     "while sudo fuser /var/lib/dpkg/lock-frontend /var/lib/dpkg/lock >/dev/null 2>&1; do sleep 5; done",
     "# removed"),
    ("workflows/pages-only-on-change", ".github/workflows/pages.yml",
     "  cancel-in-progress: false", "  cancel-in-progress: true"),
    ("workflows/apt-timeouts", ".github/workflows/gpui.yml",
     "      - name: Libraries to link, and rpmbuild\n        if: needs.scope.outputs.here == 'true'\n        timeout-minutes: 10\n",
     "      - name: Libraries to link, and rpmbuild\n        if: needs.scope.outputs.here == 'true'\n"),
    ("workflows/job-timeouts", ".github/workflows/pages.yml", "    timeout-minutes: 15\n", ""),
    ("workflows/fingerprints-branch", ".github/workflows/fingerprints.yml",
     "          persist-credentials: false\n", ""),
];

#[test]
fn untouched_repo_has_no_workflow_problems() {
    let repo = real_repo();
    let all = rules();
    assert_eq!(all.len(), 53, "expected 53 workflow rules");
    let mut problems = Vec::new();
    for r in &all {
        problems.extend((r.run)(&repo));
    }
    assert!(
        problems.is_empty(),
        "untouched repository failed workflow rules:\n{}",
        problems.iter().map(|p| p.line()).collect::<Vec<_>>().join("\n")
    );
}

#[test]
fn yaml_shape_catches_merged_printf_break() {
    // The exact 2026-09-26 step as it was merged into release.yml.
    let merged = [
        "jobs:",
        "  notify:",
        "    steps:",
        "      - name: Note in the release that it was announced",
        "        run: |",
        "          if ! grep -qF 'x' body.md; then",
        "            printf '",
        "",
        "<!-- announced in Discord -->",
        "' >> body.md",
        "          fi",
    ]
    .join("\n");
    assert_eq!(
        yaml_shape_problems(&merged),
        vec!["9: <!-- announced in Discord -->", "10: ' >> body.md", "11: fi"]
    );
}

#[test]
fn every_rule_goes_red_on_mutation() {
    let all = rules();
    let by_id: BTreeMap<&'static str, RuleFn> = all.iter().map(|r| (r.id, r.run)).collect();
    let mut covered: BTreeSet<&str> = BTreeSet::new();

    // Special case: workflows/present fails when fewer than 9 workflow files exist.
    {
        let mut repo = PatchedRepo::new(real_repo());
        let wf_entries = repo.list_dir(".github/workflows").expect("list workflows");
        for e in wf_entries.into_iter().skip(8) {
            repo.remove(&format!(".github/workflows/{}", e.name));
        }
        assert!(!by_id["workflows/present"](&repo).is_empty());
        covered.insert("workflows/present");
    }

    for &(rule_id, file, from, to) in MUTATIONS {
        let run = *by_id
            .get(rule_id)
            .unwrap_or_else(|| panic!("unknown rule id in test table: {rule_id}"));
        let base = real_repo();
        let original = base
            .read_lf(file)
            .unwrap_or_else(|e| panic!("{rule_id}: failed to read {file}: {e}"));
        assert!(
            original.contains(from),
            "{rule_id}: `from` not found in {file}: {from:?}"
        );
        let mut patched = PatchedRepo::new(base);
        patched.set_text(file, original.replacen(from, to, 1));
        let probs = run(&patched);
        assert!(!probs.is_empty(), "{rule_id}: stayed green after mutating {file}");
        assert!(
            probs.iter().all(|p| p.rule == rule_id),
            "{rule_id}: unexpected rule id: {probs:?}"
        );
        covered.insert(rule_id);
    }

    let all_ids: BTreeSet<&str> = all.iter().map(|r| r.id).collect();
    assert_eq!(covered, all_ids, "mutation table must cover every workflow rule");
}

#[test]
fn passed_record_guards_cannot_be_weakened() {
    let all = rules();
    let by_id: BTreeMap<&'static str, RuleFn> = all.iter().map(|r| (r.id, r.run)).collect();

    for (rule_id, file, from, to) in [
        (
            "workflows/gpui-scope-rules",
            ".github/workflows/gpui.yml",
            "((.workflow_run.head_repository_id | tostring) == $repo_id)",
            "true",
        ),
        (
            "workflows/gpui-scope-rules",
            ".github/workflows/gpui.yml",
            "and .expired == false",
            "and true",
        ),
        (
            "workflows/gpui-scope-rules",
            ".github/workflows/gpui.yml",
            "HEAD^1:package.json",
            "HEAD:package.json",
        ),
        (
            "workflows/release-gate-first",
            ".github/workflows/release.yml",
            "      needs.gate.result == 'success' &&\n",
            "",
        ),
        (
            "workflows/release-gate-first",
            ".github/workflows/release.yml",
            "&& needs.passed.outputs.program == 'skip'",
            "",
        ),
        (
            "workflows/release-runs-night-checks",
            ".github/workflows/release.yml",
            "passed-gpui-all-$tree",
            "passed-gpui-use-$tree",
        ),
        (
            "workflows/release-runs-night-checks",
            ".github/workflows/release.yml",
            "((.workflow_run.head_repository_id | tostring) == $repo_id)",
            "true",
        ),
    ] {
        let base = real_repo();
        let original = base.read_lf(file).expect("read workflow");
        assert!(original.contains(from), "{rule_id}: `from` not found in {file}");
        let mut patched = PatchedRepo::new(base);
        patched.set_text(file, original.replacen(from, to, 1));
        assert!(
            !by_id[rule_id](&patched).is_empty(),
            "{rule_id} stayed green after weakening {from:?} in {file}"
        );
    }
}

#[test]
fn missing_jobs_and_steps_fail_rather_than_pass() {
    let all = rules();
    let by_id: BTreeMap<&'static str, RuleFn> = all.iter().map(|r| (r.id, r.run)).collect();

    for (rule_id, file, from, to) in [
        (
            "workflows/release-antivirus-dispatch",
            ".github/workflows/release.yml",
            "\n  antivirus:\n",
            "\n  renamed-av:\n",
        ),
        (
            "workflows/secrets-in-radar",
            ".github/workflows/radar.yml",
            "run: gpui/target/release/mm-ci check-credentials",
            "run: true",
        ),
        (
            "workflows/webkit-dpkg-lock",
            ".github/workflows/site.yml",
            "- name: Install WebKit",
            "- name: Something Else",
        ),
    ] {
        let base = real_repo();
        let original = base.read_lf(file).expect("read workflow");
        let mut patched = PatchedRepo::new(base);
        patched.set_text(file, original.replacen(from, to, 1));
        assert!(
            !by_id[rule_id](&patched).is_empty(),
            "{rule_id} passed silently when target was removed"
        );
    }
}
