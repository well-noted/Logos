//! Publishing the repository `github::prepare` made to GitHub, with the person's own `gh`
//! (private first).
//!
//! Logos never reads, asks for or stores a token or password: `gh` holds the person's login and
//! Logos only runs it. There is no action here that makes a repository public; the person does
//! that on GitHub.

use std::path::Path;
use std::process::Command;

use schemars::JsonSchema;
use serde::Serialize;

use crate::describe::Description;
use crate::github::Repository;
use crate::package::Package;

/// What a command printed, when it ran.
#[derive(Debug, Clone)]
pub struct Ran {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Runs `gh` and `git` for the push; tests give it a fake, so they never reach GitHub.
pub trait Runner {
    /// Runs `program` (`gh` or `git`) with `args` in `dir`. `Err` means it could not start.
    fn run(&self, program: &str, dir: &Path, args: &[&str]) -> Result<Ran, String>;
}

/// Runs the real programs from the PATH.
pub struct System;

impl Runner for System {
    fn run(&self, program: &str, dir: &Path, args: &[&str]) -> Result<Ran, String> {
        let out = Command::new(program)
            .args(args)
            .current_dir(dir)
            .output()
            .map_err(|e| {
                if program == "gh" {
                    format!(
                        "couldn't run gh, GitHub's command-line tool (is it installed and on \
                         the PATH? see https://cli.github.com): {e}"
                    )
                } else {
                    format!("couldn't run {program}: {e}")
                }
            })?;
        Ok(Ran {
            ok: out.status.success(),
            stdout: String::from_utf8_lossy(&out.stdout).trim().to_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        })
    }
}

const SIGN_IN: &str = "gh isn't signed in to GitHub: run gh auth login in a terminal, then try \
                       again. Logos never asks for or keeps your token.";

/// Checks that `gh` is installed and signed in.
pub fn auth_status(r: &dyn Runner, dir: &Path) -> Result<(), String> {
    if r.run("gh", dir, &["auth", "status"])?.ok {
        Ok(())
    } else {
        Err(SIGN_IN.to_owned())
    }
}

/// The signed-in account's login, for the owner field's default.
pub fn default_owner(r: &dyn Runner, dir: &Path) -> Result<String, String> {
    auth_status(r, dir)?;
    let ran = r.run("gh", dir, &["api", "user", "--jq", ".login"])?;
    if ran.ok && !ran.stdout.is_empty() {
        Ok(ran.stdout)
    } else {
        Err(format!("gh couldn't tell who you are: {}", ran.stderr))
    }
}

/// A repository name from a model's name: lowercase letters, digits and hyphens.
pub fn slugify(title: &str) -> String {
    let words: Vec<String> = title
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    if words.is_empty() {
        "model".to_owned()
    } else {
        words.join("-")
    }
}

fn valid_name(s: &str, what: &str) -> Result<(), String> {
    let ok = !s.is_empty()
        && s.len() <= 100
        && !s.starts_with('-')
        && !s.starts_with('.')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.');
    if ok {
        Ok(())
    } else {
        Err(format!(
            "{what} {s:?} isn't a GitHub name (letters, digits, - _ . only)"
        ))
    }
}

/// What the person asked to push.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PushPlan {
    pub owner: String,
    pub repo: String,
    pub release: bool,
}

impl PushPlan {
    pub fn new(owner: &str, repo: &str, release: bool) -> Result<PushPlan, String> {
        valid_name(owner, "the owner")?;
        valid_name(repo, "the repository name")?;
        Ok(PushPlan {
            owner: owner.to_owned(),
            repo: repo.to_owned(),
            release,
        })
    }

    /// From `OWNER/NAME`.
    pub fn parse(full: &str, release: bool) -> Result<PushPlan, String> {
        let (owner, repo) = full
            .split_once('/')
            .ok_or_else(|| format!("{full:?} should be OWNER/NAME"))?;
        PushPlan::new(owner, repo, release)
    }

    pub fn full(&self) -> String {
        format!("{}/{}", self.owner, self.repo)
    }

    /// What the confirmation shows before anything leaves the machine.
    pub fn confirmation(&self, tag: &str, dir: &Path) -> String {
        format!(
            "Logos will create the PRIVATE repository {} on GitHub with your own gh login, and \
             push the branch main and the tag {tag} from {} to it{}. Nothing is made public: you \
             do that on GitHub if you want to.",
            self.full(),
            dir.display(),
            if self.release {
                ", then make a GitHub release of the tag with the package zip attached"
            } else {
                ""
            }
        )
    }
}

/// What was pushed.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Pushed {
    pub url: String,
    /// The release's page, when one was made.
    pub release_url: Option<String>,
    pub private: bool,
}

fn failure(what: &str, ran: &Ran) -> String {
    let text = if ran.stderr.is_empty() {
        &ran.stdout
    } else {
        &ran.stderr
    };
    format!("{what} failed: {text}")
}

/// Creates the private repository `plan` names, pushes `main` and the tag, and with
/// `plan.release` makes a release of the tag holding `package`'s zip. Never makes it public.
pub fn push(
    r: &dyn Runner,
    repository: &Repository,
    package: &Package,
    d: &Description,
    plan: &PushPlan,
) -> Result<Pushed, String> {
    let dir = repository.dir.as_path();
    auth_status(r, dir)?;
    let full = plan.full();
    // The name must be free: gh's own error for a taken one is less plain.
    if r.run("gh", dir, &["repo", "view", &full])?.ok {
        return Err(format!(
            "{full} already exists on GitHub. Choose another name, or push to it yourself."
        ));
    }
    let made = r.run(
        "gh",
        dir,
        &[
            "repo",
            "create",
            &full,
            "--private",
            "--source",
            ".",
            "--remote",
            "origin",
            "--push",
        ],
    )?;
    if !made.ok {
        if made.stderr.to_lowercase().contains("already exists") {
            return Err(format!(
                "{full} already exists on GitHub. Choose another name."
            ));
        }
        return Err(failure("gh repo create", &made));
    }
    let tagged = r.run("git", dir, &["push", "origin", &repository.tag])?;
    if !tagged.ok {
        return Err(format!(
            "{full} was created and main was pushed, but pushing the tag {} failed: {}",
            repository.tag, tagged.stderr
        ));
    }
    let mut release_url = None;
    if plan.release {
        let zip = crate::zenodo::zip_path(package);
        crate::zenodo::zip_package(package, &zip)?;
        let zip_arg = zip.to_string_lossy().into_owned();
        let title = format!("{} {}", d.title, d.version);
        let rel = r.run(
            "gh",
            dir,
            &[
                "release",
                "create",
                &repository.tag,
                &zip_arg,
                "--repo",
                &full,
                "--title",
                &title,
                "--notes",
                &title,
            ],
        )?;
        if !rel.ok {
            return Err(format!(
                "{full} was created and pushed, but the release failed: {}",
                rel.stderr
            ));
        }
        // gh prints the release's URL last.
        release_url = rel.stdout.lines().last().map(str::to_owned);
    }
    Ok(Pushed {
        url: format!("https://github.com/{full}"),
        release_url,
        private: true,
    })
}
