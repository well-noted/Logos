//! CoMSES's GitHub route (an option): a git repository holding the package in CoMSES's
//! layout, committed and tagged for the release, made with the user's own `git`. `prepare` never
//! adds a remote or pushes (`push` does, only on the person's confirmation, private, with their own
//! `gh`): otherwise the person creates the public repository, pushes the tag, makes a
//! GitHub release from it, and imports that release with CoMSES's GitHub App. CoMSES reads
//! `codemeta.json` and `CITATION.cff` from the release.

use std::path::{Path, PathBuf};
use std::process::Command;

use schemars::JsonSchema;
use serde::Serialize;

use crate::describe::Description;
use crate::package::{Package, README_FILE};

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Repository {
    pub dir: PathBuf,
    /// The release's tag, `v` and the version.
    pub tag: String,
    pub commit: String,
    /// What the person does next, in order.
    pub next: Vec<String>,
}

/// Who the commit is by, when git has no `user.name` and `user.email` of its own.
#[derive(Debug, Clone)]
pub struct Identity {
    pub name: String,
    pub email: String,
}

fn git(dir: &Path, identity: Option<&Identity>, args: &[&str]) -> Result<String, String> {
    let mut c = Command::new("git");
    if let Some(i) = identity {
        c.args(["-c", &format!("user.name={}", i.name)])
            .args(["-c", &format!("user.email={}", i.email)]);
    }
    // A release commit is plain: no signing prompt, no hooks of a template.
    c.args(["-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false"]);
    let out = c
        .args(args)
        .current_dir(dir)
        .output()
        .map_err(|e| format!("couldn't run git (is it installed and on the PATH?): {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let hint = if err.contains("user.email") || err.contains("Please tell me who you are") {
            " Set your name and email for git first: git config --global user.name \"NAME\", \
             git config --global user.email EMAIL."
        } else {
            ""
        };
        return Err(format!(
            "git {} failed: {}{hint}",
            args.join(" "),
            err.trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for entry in std::fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        if src.is_dir() {
            copy_dir(&src, &dst)?;
        } else {
            // By bytes, through the second look of the writer guard (the package already passed the first).
            let bytes = std::fs::read(&src).map_err(|e| format!("{}: {e}", src.display()))?;
            logos_nlogox::outbound::ensure_clean(&src.to_string_lossy(), &bytes)?;
            std::fs::write(&dst, bytes).map_err(|e| format!("{}: {e}", dst.display()))?;
        }
    }
    Ok(())
}

/// Makes a git repository in `dir` (empty or new) holding `package` (in CoMSES's layout),
/// with a `README.md` at the top for GitHub's page, one commit and an annotated tag.
pub fn prepare(
    package: &Package,
    d: &Description,
    dir: &Path,
    identity: Option<&Identity>,
) -> Result<Repository, String> {
    if std::fs::read_dir(dir).is_ok_and(|mut e| e.next().is_some()) {
        return Err(format!("{} isn't empty", dir.display()));
    }
    copy_dir(&package.dir, dir)?;
    let readme = package.dir.join("docs").join(README_FILE);
    if readme.is_file() {
        std::fs::copy(&readme, dir.join(README_FILE)).map_err(|e| e.to_string())?;
    }
    let tag = format!("v{}", d.version);
    git(dir, identity, &["init", "--quiet", "--initial-branch=main"])?;
    git(dir, identity, &["add", "--all"])?;
    git(
        dir,
        identity,
        &[
            "commit",
            "--quiet",
            "-m",
            &format!("{} {}", d.title, d.version),
        ],
    )?;
    git(
        dir,
        identity,
        &[
            "tag",
            "-a",
            &tag,
            "-m",
            &format!("{} {}", d.title, d.version),
        ],
    )?;
    let commit = git(dir, identity, &["rev-parse", "HEAD"])?;
    let next = vec![
        "Create an empty public repository on GitHub (CoMSES imports public repositories \
         only)."
            .to_owned(),
        format!(
            "In {}: git remote add origin https://github.com/OWNER/REPOSITORY.git, then git \
             push origin main {tag}",
            dir.display()
        ),
        format!("On GitHub, make a release from the tag {tag}."),
        "On CoMSES (https://www.comses.net/github/), install CoMSES's GitHub App for that \
         repository and import the release; check the categories it guessed for each file."
            .to_owned(),
        "The imported release is private: request a peer review if you want one, then \
         publish it on CoMSES yourself."
            .to_owned(),
    ];
    Ok(Repository {
        dir: dir.to_owned(),
        tag,
        commit,
        next,
    })
}
