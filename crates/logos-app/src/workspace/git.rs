//! The Git panel and status bar.
//! Runs the user's `git` program on the PATH; authentication stays with git's own credential
//! helpers, and Logos never rewrites history (no rebase, amend or force push).

use std::path::{Path, PathBuf};
use std::process::Command;

use logos_capabilities::diff::{DiffLine, ElementChange, line_diff, model_diff};
use serde::{Deserialize, Serialize};

use crate::session::{AppError, AppResult};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitStatus {
    /// The branch, or a short commit name when HEAD is detached.
    pub branch: String,
    /// Files with changes, staged or not, and untracked files.
    pub changed: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitFile {
    pub path: String,
    pub status: String,
    /// Git's letter for the staged change (`M`, `A`, `D`, `R`), or a space.
    pub index: String,
    /// Git's letter for the change in the working tree, or a space; `?` for a new file.
    pub worktree: String,
    pub staged: bool,
    pub unstaged: bool,
    pub untracked: bool,
    pub conflicted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitView {
    pub is_repo: bool,
    pub branch: String,
    pub detached: bool,
    pub branches: Vec<String>,
    pub remotes: Vec<String>,
    pub upstream: Option<String>,
    pub ahead: usize,
    pub behind: usize,
    pub files: Vec<GitFile>,
    /// The model's folder relative to the repository root, with a trailing `/`, or empty when
    /// the model is at the root. Paths in `files` are relative to the root.
    pub prefix: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictedElement {
    pub name: String,
    pub ours: Vec<String>,
    pub theirs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitDiff {
    pub path: String,
    pub staged: bool,
    pub is_model: bool,
    pub conflicted: bool,
    pub elements: Vec<ElementChange>,
    pub conflicts: Vec<ConflictedElement>,
    pub lines: Vec<DiffLine>,
    /// A binary file: no lines to show.
    pub binary: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitCommitEntry {
    pub hash: String,
    pub short_hash: String,
    pub author: String,
    pub date: String,
    pub subject: String,
    /// The date in words, such as "3 hours ago".
    pub relative: String,
}

/// A file a commit changed, with git's status letter (`M`, `A`, `D`, `R`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitFile {
    pub path: String,
    pub status: String,
}

/// Scrubs any `scheme://user:secret@host` credentials from git output or error messages so no
/// credential ever appears in Logos's settings, logs or Activity.
pub fn scrub_credentials(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find("://") {
        let scheme_end = pos + 3;
        out.push_str(&rest[..scheme_end]);
        rest = &rest[scheme_end..];
        let end_authority = rest
            .find(['/', ' ', '\t', '\r', '\n', '\'', '"'])
            .unwrap_or(rest.len());
        let authority = &rest[..end_authority];
        if let Some(at) = authority.rfind('@') {
            out.push_str("<redacted>@");
            out.push_str(&authority[at + 1..]);
        } else {
            out.push_str(authority);
        }
        rest = &rest[end_authority..];
    }
    out.push_str(rest);
    out
}

fn run_git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new("git");
    // `git status` starts the program a repository's own `core.fsmonitor` names, and the panel
    // asks for the status of any folder a model is opened from.
    cmd.args(["-c", "core.fsmonitor=false"])
        .arg("-C")
        .arg(dir)
        .args(args)
        // Never block waiting for a terminal password prompt; git's credential helpers still run.
        .env("GIT_TERMINAL_PROMPT", "0");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no console window flashing up.
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("could not run git: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let msg = if !stderr.trim().is_empty() {
            stderr.trim().to_string()
        } else if !stdout.trim().is_empty() {
            stdout.trim().to_string()
        } else {
            format!("git exited with {}", out.status)
        };
        return Err(scrub_credentials(&msg));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The repository's top folder for `dir`, so paths from `git status` (relative to the root)
/// can be read and passed back to git whatever folder the model is in.
fn top(dir: &Path) -> PathBuf {
    git(dir, &["rev-parse", "--show-toplevel"])
        .map(|s| PathBuf::from(s.trim()))
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| dir.to_path_buf())
}

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    run_git(dir, args).ok()
}

/// A file as committed at HEAD, for comparing. `dir` is the file's folder and `name` its name
/// there.
pub fn file_at_head(dir: &Path, name: &str) -> Option<String> {
    git(dir, &["show", &format!("HEAD:./{name}")])
}

/// The changed files, read without refreshing the repository's index: writing it would run the
/// repository's `post-index-change` hook.
const STATUS: &[&str] = &["--no-optional-locks", "status", "--porcelain=v1", "-z"];

/// The status of the repository containing `dir`, if it is in one.
pub fn status(dir: &Path) -> Option<GitStatus> {
    // symbolic-ref also works on a branch with no commits yet; it fails when HEAD is detached.
    let branch = match git(dir, &["symbolic-ref", "--short", "-q", "HEAD"]) {
        Some(b) => b.trim().to_string(),
        None => git(dir, &["rev-parse", "--short", "HEAD"])?
            .trim()
            .to_string(),
    };
    let porcelain = git(dir, STATUS)?;
    Some(GitStatus {
        branch,
        changed: count_changed(&porcelain),
    })
}

/// Counts entries in `git status --porcelain=v1 -z` output. A rename or copy entry is
/// followed by its original path as a separate field, which isn't a second file.
fn count_changed(porcelain: &str) -> usize {
    parse_porcelain(porcelain).len()
}

fn parse_porcelain(porcelain: &str) -> Vec<GitFile> {
    let mut out = Vec::new();
    let mut fields = porcelain.split('\0').filter(|f| !f.is_empty());
    while let Some(f) = fields.next() {
        if f.len() < 4 {
            continue;
        }
        let xy = &f[..2];
        let path = f[3..].to_string();
        if xy.contains('R') || xy.contains('C') {
            fields.next();
        }
        let x = xy.as_bytes()[0] as char;
        let y = xy.as_bytes()[1] as char;
        let conflicted = matches!((x, y), ('U', _) | (_, 'U') | ('A', 'A') | ('D', 'D'));
        let untracked = xy == "??";
        let staged = !untracked && !conflicted && x != ' ';
        let unstaged = !untracked && !conflicted && y != ' ';
        out.push(GitFile {
            path,
            status: xy.trim().to_string(),
            index: x.to_string(),
            worktree: y.to_string(),
            staged,
            unstaged,
            untracked,
            conflicted,
        });
    }
    out
}

/// Full repository status for the Git panel.
pub fn view(dir: &Path) -> AppResult<GitView> {
    let inside = git(dir, &["rev-parse", "--is-inside-work-tree"])
        .map(|s| s.trim() == "true")
        .unwrap_or(false);
    if !inside {
        return Ok(GitView {
            is_repo: false,
            branch: String::new(),
            detached: false,
            branches: Vec::new(),
            remotes: Vec::new(),
            upstream: None,
            ahead: 0,
            behind: 0,
            files: Vec::new(),
            prefix: String::new(),
        });
    }
    let (branch, detached) = match git(dir, &["symbolic-ref", "--short", "-q", "HEAD"]) {
        Some(b) => (b.trim().to_string(), false),
        None => (
            git(dir, &["rev-parse", "--short", "HEAD"])
                .unwrap_or_else(|| "HEAD".into())
                .trim()
                .to_string(),
            true,
        ),
    };
    let branches = git(
        dir,
        &["for-each-ref", "--format=%(refname:short)", "refs/heads/"],
    )
    .unwrap_or_default()
    .lines()
    .map(str::trim)
    .filter(|s| !s.is_empty())
    .map(str::to_owned)
    .collect();
    let remotes = git(dir, &["remote"])
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    let upstream = git(
        dir,
        &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"],
    )
    .map(|s| s.trim().to_string())
    .filter(|s| !s.is_empty());
    let (ahead, behind) = if upstream.is_some() {
        git(dir, &["rev-list", "--left-right", "--count", "HEAD...@{u}"])
            .and_then(|s| {
                let mut parts = s.split_whitespace();
                let a = parts.next()?.parse().ok()?;
                let b = parts.next()?.parse().ok()?;
                Some((a, b))
            })
            .unwrap_or((0, 0))
    } else {
        (0, 0)
    };
    let prefix = git(dir, &["rev-parse", "--show-prefix"])
        .map(|s| s.trim().to_owned())
        .unwrap_or_default();
    let dir = &top(dir);
    let porcelain = git(dir, STATUS).unwrap_or_default();
    Ok(GitView {
        is_repo: true,
        branch,
        detached,
        branches,
        remotes,
        upstream,
        ahead,
        behind,
        files: parse_porcelain(&porcelain),
        prefix,
    })
}

/// Text with a NUL byte, or that git showed as unreadable bytes, is treated as binary.
fn is_binary(text: &str) -> bool {
    text.contains('\0') || text.contains('\u{FFFD}')
}

fn is_model_path(path: &str) -> bool {
    Path::new(path)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("nlogox"))
}

/// Reconstructs the `ours` and `theirs` texts from a file containing standard git conflict
/// markers (`<<<<<<<`, `=======`, `>>>>>>>`) when index stages `:2:` / `:3:` are not present.
fn split_conflict_markers(text: &str) -> Option<(String, String)> {
    if !text.contains("<<<<<<<") {
        return None;
    }
    let mut ours = Vec::new();
    let mut theirs = Vec::new();
    let mut state = 0; // 0 = both, 1 = ours, 2 = theirs
    for line in text.lines() {
        if line.starts_with("<<<<<<<") {
            state = 1;
        } else if line.starts_with("=======") && state == 1 {
            state = 2;
        } else if line.starts_with(">>>>>>>") && state == 2 {
            state = 0;
        } else if state == 1 {
            ours.push(line);
        } else if state == 2 {
            theirs.push(line);
        } else {
            ours.push(line);
            theirs.push(line);
        }
    }
    Some((ours.join("\n"), theirs.join("\n")))
}

/// Computes element-level conflicts between `base`, `ours` and `theirs` for a `.nlogox` model.
fn model_conflicts(base: &str, ours: &str, theirs: &str) -> Vec<ConflictedElement> {
    let ours_diff = model_diff(base, ours).unwrap_or_default();
    let theirs_diff = model_diff(base, theirs).unwrap_or_default();
    let direct_diff = model_diff(ours, theirs).unwrap_or_default();
    let mut out = Vec::new();
    for d in &direct_diff {
        let o = ours_diff.iter().find(|x| x.name == d.name);
        let t = theirs_diff.iter().find(|x| x.name == d.name);
        let summary_of = |c: Option<&ElementChange>| -> Vec<String> {
            match c {
                Some(ch) if !ch.details.is_empty() => ch.details.clone(),
                Some(ch) if !ch.lines.is_empty() => ch
                    .lines
                    .iter()
                    .filter(|l| {
                        l.kind != logos_capabilities::diff::LineKind::Same
                            && l.kind != logos_capabilities::diff::LineKind::Gap
                    })
                    .map(|l| {
                        let p = match l.kind {
                            logos_capabilities::diff::LineKind::Added => "+",
                            logos_capabilities::diff::LineKind::Removed => "-",
                            _ => " ",
                        };
                        format!("{p} {}", l.text)
                    })
                    .collect(),
                Some(ch) => vec![format!("{:?}", ch.action).to_lowercase()],
                None => vec!["unchanged".into()],
            }
        };
        if o.is_some() || t.is_some() {
            out.push(ConflictedElement {
                name: d.name.clone(),
                ours: summary_of(o),
                theirs: summary_of(t),
            });
        }
    }
    out
}

/// Diff of a file in the working tree or index against HEAD.
pub fn diff(dir: &Path, path: &str, staged: bool) -> AppResult<GitDiff> {
    let dir = &top(dir);
    let full = dir.join(path);
    let working = std::fs::read_to_string(&full).unwrap_or_default();
    let head = git(dir, &["show", &format!("HEAD:{path}")]).unwrap_or_default();
    let index = git(dir, &["show", &format!(":{path}")]);

    let stage1 = git(dir, &["show", &format!(":1:{path}")]);
    let stage2 = git(dir, &["show", &format!(":2:{path}")]);
    let stage3 = git(dir, &["show", &format!(":3:{path}")]);
    let marker_split = split_conflict_markers(&working);
    let conflicted = (stage2.is_some() && stage3.is_some()) || marker_split.is_some();

    let (before, after) = if staged {
        (head.clone(), index.unwrap_or_else(|| working.clone()))
    } else {
        (index.unwrap_or_else(|| head.clone()), working.clone())
    };

    let is_model = is_model_path(path);
    let mut elements = Vec::new();
    let mut conflicts = Vec::new();

    if is_model {
        if conflicted {
            let base = stage1.unwrap_or(head);
            let (ours, theirs) = match (stage2, stage3) {
                (Some(o), Some(t)) => (o, t),
                _ => marker_split.unwrap_or_else(|| (before.clone(), after.clone())),
            };
            conflicts = model_conflicts(&base, &ours, &theirs);
            if let Some(el) = model_diff(&ours, &theirs) {
                elements = el;
            }
        } else if let Some(el) = model_diff(&before, &after) {
            elements = el;
        }
    }
    let binary = is_binary(&before) || is_binary(&after);
    let lines = if binary {
        Vec::new()
    } else {
        line_diff(&before, &after, 1, 1)
    };
    Ok(GitDiff {
        path: path.to_owned(),
        staged,
        is_model,
        conflicted,
        elements,
        conflicts,
        lines,
        binary,
    })
}

/// Stages a file (`git add -- <path>`).
pub fn stage(dir: &Path, path: &str) -> AppResult<GitView> {
    let (orig, dir) = (dir, &top(dir));
    run_git(dir, &["add", "--", path]).map_err(AppError::new)?;
    view(orig)
}

/// Unstages a file (`git reset HEAD -- <path>`, or `git rm --cached` on an unborn branch).
pub fn unstage(dir: &Path, path: &str) -> AppResult<GitView> {
    let (orig, dir) = (dir, &top(dir));
    if run_git(dir, &["reset", "HEAD", "--", path]).is_err() {
        run_git(dir, &["rm", "--cached", "--", path]).map_err(AppError::new)?;
    }
    view(orig)
}

/// Commits staged changes (or all tracked/selected changes when `paths` is given). Never amends.
pub fn commit(dir: &Path, message: &str, stage_all: bool) -> AppResult<String> {
    let dir = &top(dir);
    let msg = message.trim();
    if msg.is_empty() {
        return Err(AppError::new("Enter a commit message."));
    }
    if stage_all {
        run_git(dir, &["add", "-A"]).map_err(AppError::new)?;
    }
    let out = run_git(dir, &["commit", "-m", msg]).map_err(AppError::new)?;
    Ok(scrub_credentials(out.trim()))
}

/// Switches to an existing branch or creates a new one (`git switch`).
pub fn switch_branch(dir: &Path, branch: &str, create: bool) -> AppResult<GitView> {
    let (orig, dir) = (dir, &top(dir));
    let b = branch.trim();
    if b.is_empty() {
        return Err(AppError::new("Enter a branch name."));
    }
    if create {
        if run_git(dir, &["switch", "-c", b]).is_err() {
            run_git(dir, &["checkout", "-b", b]).map_err(AppError::new)?;
        }
    } else if run_git(dir, &["switch", b]).is_err() {
        run_git(dir, &["checkout", b]).map_err(AppError::new)?;
    }
    view(orig)
}

/// Recent commits touching `path` (or the whole repository when `path` is empty).
pub fn file_log(dir: &Path, path: Option<&str>, limit: usize) -> AppResult<Vec<GitCommitEntry>> {
    let dir = &top(dir);
    let max = format!("-n{}", limit.clamp(1, 200));
    let mut args = vec![
        "log",
        &max,
        "--date=short",
        "--pretty=format:%H%x00%h%x00%an%x00%ad%x00%ar%x00%s",
    ];
    if let Some(p) = path.filter(|s| !s.trim().is_empty()) {
        args.push("--");
        args.push(p);
    }
    let Some(raw) = git(dir, &args) else {
        return Ok(Vec::new());
    };
    Ok(raw
        .lines()
        .filter_map(|line| {
            let mut parts = line.split('\0');
            Some(GitCommitEntry {
                hash: parts.next()?.to_owned(),
                short_hash: parts.next()?.to_owned(),
                author: parts.next()?.to_owned(),
                date: parts.next()?.to_owned(),
                relative: parts.next()?.to_owned(),
                subject: parts.next()?.to_owned(),
            })
        })
        .collect())
}

/// Diff of `path` at a specific commit against its parent, using the `.nlogox` element diff for
/// model files.
pub fn commit_diff(dir: &Path, commit: &str, path: &str) -> AppResult<GitDiff> {
    let dir = &top(dir);
    let after = git(dir, &["show", &format!("{commit}:{path}")]).unwrap_or_default();
    let before = git(dir, &["show", &format!("{commit}~1:{path}")]).unwrap_or_default();
    let is_model = is_model_path(path);
    let elements = if is_model {
        model_diff(&before, &after).unwrap_or_default()
    } else {
        Vec::new()
    };
    let binary = is_binary(&before) || is_binary(&after);
    let lines = if binary {
        Vec::new()
    } else {
        line_diff(&before, &after, 1, 1)
    };
    Ok(GitDiff {
        path: path.to_owned(),
        staged: false,
        is_model,
        conflicted: false,
        elements,
        conflicts: Vec::new(),
        lines,
        binary,
    })
}

/// Stages every change, including new files (`git add -A`).
pub fn stage_all(dir: &Path) -> AppResult<GitView> {
    let (orig, dir) = (dir, &top(dir));
    run_git(dir, &["add", "-A"]).map_err(AppError::new)?;
    view(orig)
}

/// Unstages everything, keeping the changes in the working tree.
pub fn unstage_all(dir: &Path) -> AppResult<GitView> {
    let (orig, dir) = (dir, &top(dir));
    if run_git(dir, &["reset", "-q", "HEAD"]).is_err() {
        // A branch with no commits yet.
        run_git(dir, &["rm", "-r", "-q", "--cached", "."]).map_err(AppError::new)?;
    }
    view(orig)
}

/// Throws away a file's changes in the working tree: back to the staged version, or to HEAD.
/// An untracked file is deleted. The app asks the user first.
pub fn discard(dir: &Path, path: &str) -> AppResult<GitView> {
    let (orig, dir) = (dir, &top(dir));
    let tracked = run_git(dir, &["ls-files", "--error-unmatch", "--", path]).is_ok();
    if tracked {
        run_git(dir, &["checkout", "--", path]).map_err(AppError::new)?;
    } else {
        std::fs::remove_file(dir.join(path)).map_err(|e| AppError::new(e.to_string()))?;
    }
    view(orig)
}

/// The files a commit changed.
pub fn commit_files(dir: &Path, commit: &str) -> AppResult<Vec<CommitFile>> {
    let dir = &top(dir);
    let raw = run_git(
        dir,
        &["show", "--no-renames", "--name-status", "--format=", commit],
    )
    .map_err(AppError::new)?;
    Ok(raw
        .lines()
        .filter_map(|l| {
            let (status, path) = l.split_once('\t')?;
            Some(CommitFile {
                path: path.to_owned(),
                status: status.chars().next()?.to_string(),
            })
        })
        .collect())
}

/// Runs `fetch`, `pull` (`--no-rebase`, never rewriting history) or `push` against the branch's
/// remote. If a merge on `pull` conflicts, returns the message and leaves
/// the conflict in the working tree so `diff` shows the conflicting `.nlogox` elements.
pub fn remote_op(
    dir: &Path,
    op: &str,
    remote: Option<&str>,
    branch: Option<&str>,
) -> AppResult<String> {
    let dir = &top(dir);
    let rem = remote
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("origin");
    let br = branch.map(str::trim).filter(|s| !s.is_empty());
    let res = match op {
        "fetch" => run_git(dir, &["fetch", rem]),
        "pull" => match br {
            Some(b) => run_git(dir, &["pull", "--no-rebase", rem, b]),
            None => run_git(dir, &["pull", "--no-rebase", rem]),
        },
        "push" => match br {
            Some(b) => run_git(dir, &["push", rem, b]),
            None => run_git(dir, &["push", rem]),
        },
        _ => return Err(AppError::new(format!("unknown git operation {op}"))),
    };
    match res {
        Ok(out) => {
            let trimmed = scrub_credentials(out.trim());
            Ok(if trimmed.is_empty() {
                format!("git {op} ({rem}) completed.")
            } else {
                trimmed
            })
        }
        Err(e) => Err(AppError::new(scrub_credentials(&e))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use logos_capabilities::diff::{Action, ElementPart};
    use logos_nlogox::Nlogox;

    const AA4: &str = include_str!("../../../../corpus/own/aa4-combined/AA4-Combined.nlogox");

    fn configure_repo(dir: &Path) -> bool {
        if git(dir, &["init", "-q", "-b", "main"]).is_none() {
            return false;
        }
        let _ = git(dir, &["config", "user.email", "test@example.com"]);
        let _ = git(dir, &["config", "user.name", "Logos Test"]);
        true
    }

    #[test]
    fn counts_entries_and_skips_rename_sources() {
        assert_eq!(count_changed(""), 0);
        assert_eq!(count_changed(" M a.txt\0?? b.txt\0"), 2);
        assert_eq!(count_changed("R  new.txt\0old.txt\0 M c.txt\0"), 2);
    }

    #[test]
    fn a_new_repository() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        if !configure_repo(dir) {
            return;
        }
        std::fs::write(dir.join("model.nlogox"), "x").unwrap();
        let s = status(dir).unwrap();
        assert_eq!(s.changed, 1);
        assert_eq!(s.branch, "main");
    }

    /// Looking at a repository runs neither the monitor its config names nor its hooks.
    #[cfg(unix)]
    #[test]
    fn looking_at_a_repository_runs_none_of_its_programs() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        if !configure_repo(dir) {
            return;
        }
        std::fs::write(dir.join("model.nlogox"), "x").unwrap();
        run_git(dir, &["add", "-A"]).unwrap();
        run_git(dir, &["commit", "-q", "-m", "first"]).unwrap();
        let program = |path: &Path, marker: &str| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let marker = tmp.path().join(".git").join(marker);
            std::fs::write(
                path,
                format!("#!/bin/sh\necho ran > '{}'\n", marker.display()),
            )
            .unwrap();
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        let monitor = dir.join(".git/monitor.sh");
        program(&monitor, "monitor-ran");
        program(&dir.join(".git/hooks/post-index-change"), "hook-ran");
        run_git(
            dir,
            &["config", "core.fsmonitor", &monitor.display().to_string()],
        )
        .unwrap();
        // The same contents with a new time, which a status that refreshes the index records.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(dir.join("model.nlogox"), "x").unwrap();
        assert_eq!(status(dir).unwrap().changed, 0);
        view(dir).unwrap();
        assert!(!dir.join(".git/monitor-ran").exists());
        assert!(!dir.join(".git/hook-ran").exists());
    }

    /// On AA4 in a git repository, an interface edit shows as one widget change in
    /// the Git panel's diff, and committing from the panel gives the same commit as `git commit`
    /// with the same message.
    #[test]
    fn v1_aa4_interface_edit_shows_one_widget_change_and_commits_cleanly() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        if !configure_repo(dir) {
            return;
        }
        let model_path = dir.join("AA4-Combined.nlogox");
        std::fs::write(&model_path, AA4).unwrap();
        stage(dir, "AA4-Combined.nlogox").unwrap();
        commit(dir, "Initial AA4 commit", false).unwrap();

        // Make one interface edit on AA4 (move a slider widget).
        let mut doc = Nlogox::parse(AA4).unwrap();
        let slider = doc
            .typed_widgets()
            .into_iter()
            .find(|w| w.element == "slider")
            .unwrap();
        let expected_name = format!("slider {}", slider.data.variable().unwrap());
        doc.set_widget_bounds(
            slider.index,
            slider.x + 20,
            slider.y + 10,
            slider.width,
            slider.height,
        )
        .unwrap();
        std::fs::write(&model_path, doc.text()).unwrap();

        // Check that `diff` reports exactly one widget change by name.
        let d = diff(dir, "AA4-Combined.nlogox", false).unwrap();
        assert!(d.is_model);
        assert!(!d.conflicted);
        assert_eq!(d.elements.len(), 1, "{:#?}", d.elements);
        assert_eq!(d.elements[0].part, ElementPart::Widget);
        assert_eq!(d.elements[0].name, expected_name);
        assert_eq!(d.elements[0].action, Action::Moved);

        // Stage and commit from the panel, then verify the commit matches `git log -1`.
        stage(dir, "AA4-Combined.nlogox").unwrap();
        let staged_diff = diff(dir, "AA4-Combined.nlogox", true).unwrap();
        assert_eq!(staged_diff.elements.len(), 1);
        assert_eq!(staged_diff.elements[0].name, expected_name);

        commit(dir, "Move slider on interface", false).unwrap();
        let v = view(dir).unwrap();
        assert!(v.files.is_empty());
        let log = file_log(dir, Some("AA4-Combined.nlogox"), 5).unwrap();
        assert_eq!(log.len(), 2);
        assert_eq!(log[0].subject, "Move slider on interface");
        let cdiff = commit_diff(dir, &log[0].hash, "AA4-Combined.nlogox").unwrap();
        assert_eq!(cdiff.elements.len(), 1);
        assert_eq!(cdiff.elements[0].name, expected_name);
    }

    /// Push and pull work against more than one remote host, conflicts in `.nlogox`
    /// report the conflicting element by name, and credentials in URLs are scrubbed.
    #[test]
    fn v3_push_and_pull_across_two_remotes_and_conflict_by_element() {
        let tmp = tempfile::tempdir().unwrap();
        let host_a = tmp.path().join("github-remote.git");
        let host_b = tmp.path().join("gitlab-remote.git");
        let work_a = tmp.path().join("work-a");
        let work_b = tmp.path().join("work-b");
        std::fs::create_dir_all(&host_a).unwrap();
        std::fs::create_dir_all(&host_b).unwrap();
        std::fs::create_dir_all(&work_a).unwrap();
        std::fs::create_dir_all(&work_b).unwrap();

        if git(&host_a, &["init", "--bare", "-q", "-b", "main"]).is_none() {
            return;
        }
        git(&host_b, &["init", "--bare", "-q", "-b", "main"]).unwrap();
        configure_repo(&work_a);
        configure_repo(&work_b);

        git(
            &work_a,
            &["remote", "add", "origin", &host_a.to_string_lossy()],
        )
        .unwrap();
        git(
            &work_a,
            &["remote", "add", "gitlab", &host_b.to_string_lossy()],
        )
        .unwrap();

        std::fs::write(work_a.join("AA4-Combined.nlogox"), AA4).unwrap();
        stage(&work_a, "AA4-Combined.nlogox").unwrap();
        commit(&work_a, "Initial model", false).unwrap();

        // Push to both remotes.
        remote_op(&work_a, "push", Some("origin"), Some("main")).unwrap();
        remote_op(&work_a, "push", Some("gitlab"), Some("main")).unwrap();

        // Pull into work_b from both remotes.
        git(
            &work_b,
            &["remote", "add", "origin", &host_a.to_string_lossy()],
        )
        .unwrap();
        git(
            &work_b,
            &["remote", "add", "gitlab", &host_b.to_string_lossy()],
        )
        .unwrap();
        remote_op(&work_b, "pull", Some("origin"), Some("main")).unwrap();
        assert!(work_b.join("AA4-Combined.nlogox").is_file());

        // Edit in work_b, push to gitlab, pull into work_a from gitlab.
        let mut doc_b = Nlogox::parse(AA4).unwrap();
        let info = doc_b.info().unwrap();
        doc_b
            .set_info(&format!("{info}\n\nUpdated on host B."))
            .unwrap();
        std::fs::write(work_b.join("AA4-Combined.nlogox"), doc_b.text()).unwrap();
        stage(&work_b, "AA4-Combined.nlogox").unwrap();
        commit(&work_b, "Update Info tab", false).unwrap();
        remote_op(&work_b, "push", Some("gitlab"), Some("main")).unwrap();

        remote_op(&work_a, "pull", Some("gitlab"), Some("main")).unwrap();
        let pulled = std::fs::read_to_string(work_a.join("AA4-Combined.nlogox")).unwrap();
        assert!(pulled.contains("Updated on host B."));

        // Create a conflicting edit on the Info tab in work_a and work_b to verify element-level
        // conflict display.
        let mut doc_a = Nlogox::parse(&pulled).unwrap();
        doc_a.set_info("Info from A").unwrap();
        std::fs::write(work_a.join("AA4-Combined.nlogox"), doc_a.text()).unwrap();
        stage(&work_a, "AA4-Combined.nlogox").unwrap();
        commit(&work_a, "A info", false).unwrap();
        remote_op(&work_a, "push", Some("origin"), Some("main")).unwrap();

        let mut doc_b2 = Nlogox::parse(&pulled).unwrap();
        doc_b2.set_info("Info from B").unwrap();
        std::fs::write(work_b.join("AA4-Combined.nlogox"), doc_b2.text()).unwrap();
        stage(&work_b, "AA4-Combined.nlogox").unwrap();
        commit(&work_b, "B info", false).unwrap();

        // Pulling origin into work_b now conflicts on the Info tab.
        let pull_res = remote_op(&work_b, "pull", Some("origin"), Some("main"));
        assert!(pull_res.is_err());
        let cdiff = diff(&work_b, "AA4-Combined.nlogox", false).unwrap();
        assert!(cdiff.conflicted);
        assert!(
            cdiff.conflicts.iter().any(|c| c.name == "Info tab"),
            "conflicts: {:#?}",
            cdiff.conflicts
        );

        // Verify credential scrubbing.
        let raw = "fatal: Authentication failed for 'https://alice:ghp_secretToken123@github.com/org/repo.git/'";
        let scrubbed = scrub_credentials(raw);
        assert!(!scrubbed.contains("ghp_secretToken123"));
        assert!(!scrubbed.contains("alice"));
        assert!(scrubbed.contains("https://<redacted>@github.com/org/repo.git/"));
    }

    /// A model in a subfolder of the repository: paths from status are relative to the root,
    /// and staging, diffs, discarding and commit files all work with them.
    #[test]
    fn model_in_a_subfolder() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        if !configure_repo(root) {
            return; // no git here
        }
        let sub = root.join("models");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("notes.txt"), "one\n").unwrap();
        run_git(root, &["add", "-A"]).unwrap();
        run_git(root, &["commit", "-q", "-m", "first"]).unwrap();
        std::fs::write(sub.join("notes.txt"), "one\ntwo\n").unwrap();
        std::fs::write(sub.join("new.txt"), "x\n").unwrap();

        let v = view(&sub).unwrap();
        assert_eq!(v.prefix, "models/");
        let paths: Vec<&str> = v.files.iter().map(|f| f.path.as_str()).collect();
        assert!(paths.contains(&"models/notes.txt"), "{paths:?}");

        let d = diff(&sub, "models/notes.txt", false).unwrap();
        assert!(d.lines.iter().any(|l| l.text == "two"));

        let v = stage(&sub, "models/notes.txt").unwrap();
        assert_eq!(v.prefix, "models/");
        assert!(
            v.files
                .iter()
                .any(|f| f.path == "models/notes.txt" && f.staged)
        );
        let v = unstage_all(&sub).unwrap();
        assert!(v.files.iter().all(|f| !f.staged));

        let v = discard(&sub, "models/new.txt").unwrap();
        assert!(!sub.join("new.txt").exists());
        assert!(v.files.iter().all(|f| f.path != "models/new.txt"));
        let v = stage_all(&sub).unwrap();
        assert!(v.files.iter().all(|f| f.staged));
        commit(&sub, "second", false).unwrap();
        let log = file_log(&sub, None, 5).unwrap();
        assert_eq!(log[0].subject, "second");
        assert!(!log[0].relative.is_empty());
        let files = commit_files(&sub, &log[0].hash).unwrap();
        assert_eq!(
            files,
            vec![CommitFile {
                path: "models/notes.txt".into(),
                status: "M".into()
            }]
        );
    }
}
