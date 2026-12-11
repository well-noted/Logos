// Shared with logos-experiment (its build.rs includes this file, and tests/version.rs includes
// it to test `pick_commit`): puts the commit the program was built from in `LOGOS_COMMIT`, for
// `logos --version` and the replay manifest's build id. It is `COMMIT_LEN` (12) characters of
// the commit id, taken from the first source that has one:
//
//   1. the environment variable `LOGOS_BUILD_SHA` (or `LOGOS_COMMIT`): a build
//      that knows its commit and has no `.git` (CI) can name it;
//   2. `git rev-parse HEAD` in a checkout that tracks this crate, with `-dirty` added when
//      tracked files have uncommitted changes;
//   3. the file `build-sha.txt`, which `git archive` fills in (`$Format:%H$` plus `export-subst`
//      in `.gitattributes`), so a source tarball made by `git archive` names its commit with no
//      environment variable and no `.git`;
//   4. `unknown`. Never an error: metadata must not stop a build.
//
// Why export-subst as the last fallback and not the first: a developer's checkout has the
// literal `$Format:%H$` there, and git is more exact (it sees dirty trees); the environment
// variable wins so a CI job can override both.

use std::process::Command;

const COMMIT_LEN: usize = 12;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8(out.stdout).ok()?.trim().to_owned())
}

fn is_hex(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// Chooses the commit text from what each source found. `env` is the variable's value, `git_sha`
/// the full or short id from git, `dirty` whether git saw uncommitted changes, `subst` the
/// contents of `build-sha.txt`.
fn pick_commit(
    env: Option<&str>,
    git_sha: Option<&str>,
    dirty: bool,
    subst: Option<&str>,
) -> String {
    let short = |s: &str| s.chars().take(COMMIT_LEN).collect::<String>();
    if let Some(e) = env.map(str::trim).filter(|e| !e.is_empty()) {
        return short(e);
    }
    if let Some(g) = git_sha.map(str::trim).filter(|g| is_hex(g)) {
        let sha = short(g);
        return if dirty { format!("{sha}-dirty") } else { sha };
    }
    // An unexpanded `$Format:%H$` (a git checkout, not an archive) is not hex, so it is skipped.
    if let Some(s) = subst.map(str::trim).filter(|s| is_hex(s)) {
        return short(s);
    }
    "unknown".to_owned()
}

fn emit_commit() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=LOGOS_BUILD_SHA");
    println!("cargo:rerun-if-env-changed=LOGOS_COMMIT");
    println!("cargo:rerun-if-changed=../logos-cli/build-sha.txt");
    let env = std::env::var("LOGOS_BUILD_SHA")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| std::env::var("LOGOS_COMMIT").ok());
    let mut git_sha = None;
    let mut dirty = false;
    // Only a checkout that tracks this crate counts: a source tree unpacked inside some other
    // repository must not report that repository's commit.
    if env.as_deref().is_none_or(|e| e.trim().is_empty())
        && git(&["ls-files", "--error-unmatch", "build.rs"]).is_some()
    {
        // A new commit changes HEAD (or the branch file it names), so build again then.
        for path in ["HEAD", "logs/HEAD"] {
            if let Some(p) = git(&["rev-parse", "--git-path", path]) {
                println!("cargo:rerun-if-changed={p}");
            }
        }
        git_sha = git(&["rev-parse", "HEAD"]);
        dirty =
            git(&["status", "--porcelain", "--untracked-files=no"]).is_some_and(|s| !s.is_empty());
    }
    let subst = std::fs::read_to_string("../logos-cli/build-sha.txt").ok();
    let commit = pick_commit(env.as_deref(), git_sha.as_deref(), dirty, subst.as_deref());
    println!("cargo:rustc-env=LOGOS_COMMIT={commit}");
}
