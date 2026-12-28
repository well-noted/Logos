//! The data access the user confirmed on this computer.
//!
//! Grants are kept in `logos.toml`, which anyone can write: a cloned repository, an unpacked
//! archive, a colleague's share, model code or a notebook, an editor. So the app records what
//! the user set, outside the project, in Logos's configuration folder: each project's
//! `[data.access]` table, the canonical location each grant leads to, and `[python]
//! interpreter`, with a fingerprint (SHA-256) of all of them and the canonical project folder.
//! The record is written when the user changes data access in the app (the chat's Data control
//! or the Project page) and when they allow what `logos.toml` asks for.
//!
//! What applies is [`standing`]: everything `logos.toml` says when it matches the record, and
//! otherwise only what the user confirmed and the file still asks for. A grant applies only
//! where the file and the record both have it and it still leads where it did; subfolders
//! only when both say so; local-only when either says so; the exclusions of both. The
//! interpreter is started only when it is the confirmed one. Removing or narrowing something
//! takes effect at once; anything new or wider waits for the user ([`Held`]). A project that
//! arrives with grants, or whose grants were made before Logos kept this record, has none
//! confirmed and starts with none.
//!
//! The record raises the bar; it is not a boundary against programs running as the user,
//! which can write the configuration folder as well as the project.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::Project;
use crate::access::{DataAccess, DataGrant};

/// The file the record is kept in, in Logos's configuration folder.
pub const FILE: &str = "confirmed-grants.json";

/// Changes when what the fingerprint covers changes, so older records ask again.
const VERSION: &str = "logos-confirmed-grants-1";

/// One grant as confirmed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmedGrant {
    /// As `logos.toml` gives it.
    pub path: String,
    pub subfolders: bool,
    /// Where it led: see [`resolve`].
    pub target: String,
}

/// A project's data access as the user confirmed it, or (from [`asked`]) as `logos.toml` asks
/// for it now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Confirmed {
    /// The canonical project folder.
    pub project: String,
    pub grants: Vec<ConfirmedGrant>,
    pub exclude: Vec<String>,
    pub local_only: bool,
    pub interpreter: Option<String>,
    /// `allow-hard-links`; records made before it was kept don't have it.
    #[serde(default)]
    pub hard_links: bool,
    /// SHA-256 of the fields above.
    pub fingerprint: String,
    /// Milliseconds since 1970-01-01 UTC; 0 for what is asked.
    pub confirmed_ms: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Stored {
    projects: Vec<Confirmed>,
}

/// A path as the file system resolves it now: canonical, or for a location that doesn't exist,
/// its nearest existing folder's canonical path with the rest appended (so a folder made later
/// in the ordinary way leads where it was expected to). A link anywhere on the way is followed,
/// so a folder that has become a junction or symlink resolves to somewhere else.
pub fn resolve(p: &Path) -> String {
    let mut rest = Vec::new();
    let mut at = p.to_path_buf();
    loop {
        if let Ok(mut c) = std::fs::canonicalize(&at) {
            for r in rest.iter().rev() {
                c.push(r);
            }
            return c.to_string_lossy().into_owned();
        }
        match (at.file_name(), at.parent()) {
            (Some(n), Some(parent)) => {
                rest.push(n.to_os_string());
                at = parent.to_path_buf();
            }
            _ => return p.to_string_lossy().into_owned(),
        }
    }
}

/// A grant's path for comparing: `/` separators, no trailing `/`.
fn norm(p: &str) -> String {
    let p = p.trim().replace('\\', "/");
    let t = p.trim_end_matches('/');
    if t.is_empty() || t.ends_with(':') {
        p
    } else {
        t.to_owned()
    }
}

fn clean_interpreter(i: Option<&str>) -> Option<String> {
    i.map(str::trim)
        .filter(|i| !i.is_empty())
        .map(str::to_owned)
}

/// Whether a program path names another computer (`\\server\share`, `//server/share`,
/// `\\?\UNC\...`) or a device path, which Logos never starts.
pub fn network_path(p: &str) -> bool {
    let p = p.trim();
    let head: String = p.chars().take(2).collect();
    matches!(head.as_str(), r"\\" | "//" | r"\/" | r"/\")
}

fn fingerprint(c: &Confirmed) -> String {
    let mut grants: Vec<(String, bool, &str)> = c
        .grants
        .iter()
        .map(|g| (norm(&g.path), g.subfolders, g.target.as_str()))
        .collect();
    grants.sort();
    let mut exclude: Vec<&str> = c.exclude.iter().map(|e| e.trim()).collect();
    exclude.sort();
    exclude.dedup();
    let fields = (
        VERSION,
        &c.project,
        grants,
        exclude,
        c.local_only,
        &c.interpreter,
    );
    // Covered only when on, so records made before it was kept still match.
    let text = if c.hard_links {
        serde_json::to_string(&(fields, "allow-hard-links"))
    } else {
        serde_json::to_string(&fields)
    }
    .unwrap_or_default();
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn canonical_dir(dir: &Path) -> String {
    resolve(dir)
}

/// What a project folder's `logos.toml` asks for now, resolved.
pub fn asked(dir: &Path, access: &DataAccess, interpreter: Option<&str>) -> Confirmed {
    let base = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let grants = access
        .grants
        .iter()
        .map(|g| {
            let raw = Path::new(g.path.trim());
            let full: PathBuf = if raw.is_absolute() {
                raw.to_path_buf()
            } else {
                base.join(raw)
            };
            ConfirmedGrant {
                path: g.path.clone(),
                subfolders: g.subfolders,
                target: resolve(&full),
            }
        })
        .collect();
    let mut c = Confirmed {
        project: canonical_dir(dir),
        grants,
        exclude: access
            .exclude
            .iter()
            .map(|e| e.trim().to_owned())
            .filter(|e| !e.is_empty())
            .collect(),
        local_only: access.local_only,
        interpreter: clean_interpreter(interpreter),
        hard_links: access.hard_links,
        fingerprint: String::new(),
        confirmed_ms: 0,
    };
    c.fingerprint = fingerprint(&c);
    c
}

/// The data access and interpreter a parsed project asks for; none for a folder without
/// `logos.toml`.
pub fn of_project(
    project: Option<&Project>,
) -> Result<(DataAccess, Option<String>), crate::ProjectError> {
    let Some(p) = project else {
        return Ok((DataAccess::default(), None));
    };
    let access = p.data_access()?;
    let interpreter = p.python()?.and_then(|py| py.interpreter);
    Ok((access, clean_interpreter(interpreter.as_deref())))
}

fn load(store: &Path) -> Stored {
    std::fs::read_to_string(store.join(FILE))
        .ok()
        .and_then(|t| serde_json::from_str::<Stored>(&t).ok())
        .unwrap_or_default()
}

fn save(store: &Path, s: &Stored) -> std::io::Result<()> {
    std::fs::create_dir_all(store)?;
    let path = store.join(FILE);
    let text = serde_json::to_string_pretty(s).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &path)
}

/// The record for a project folder, if the user ever confirmed its data access here. A record
/// whose fingerprint doesn't match its own fields (edited by hand) is ignored.
pub fn find(store: &Path, dir: &Path) -> Option<Confirmed> {
    let project = canonical_dir(dir);
    load(store)
        .projects
        .into_iter()
        .find(|c| c.project == project)
        .filter(|c| fingerprint(c) == c.fingerprint)
}

/// What a confirmation covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// Everything `logos.toml` asks for: the user allowed it.
    All,
    /// `[data.access]`: the user changed it in the app. A held interpreter stays held.
    Access,
    /// `[python] interpreter`: the user set it on the Project page. Held grants stay held.
    Interpreter,
}

/// Records what the user confirmed for a project folder and returns the record.
pub fn confirm(
    store: &Path,
    dir: &Path,
    access: &DataAccess,
    interpreter: Option<&str>,
    part: Part,
) -> std::io::Result<Confirmed> {
    let now = asked(dir, access, interpreter);
    let old = find(store, dir);
    let mut c = match (part, old) {
        (Part::All, _) | (Part::Access, None) => Confirmed {
            interpreter: if part == Part::All {
                now.interpreter.clone()
            } else {
                None
            },
            ..now
        },
        (Part::Access, Some(old)) => Confirmed {
            interpreter: old.interpreter,
            ..now
        },
        (Part::Interpreter, old) => {
            let old = old.unwrap_or_else(|| asked(dir, &DataAccess::default(), None));
            Confirmed {
                interpreter: now.interpreter,
                ..old
            }
        }
    };
    c.confirmed_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    c.fingerprint = fingerprint(&c);
    let mut s = load(store);
    s.projects.retain(|p| p.project != c.project);
    s.projects.push(c.clone());
    save(store, &s)?;
    Ok(c)
}

/// The project in `dir`; none when it has no `logos.toml`.
fn open(dir: &Path) -> Result<Option<Project>, crate::ProjectError> {
    match Project::open(dir) {
        Ok(p) => Ok(Some(p)),
        Err(crate::ProjectError::Read { source, .. })
            if source.kind() == std::io::ErrorKind::NotFound =>
        {
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

/// Records what the `logos.toml` in `dir` says now (nothing when there is none) as confirmed.
pub fn confirm_project(store: &Path, dir: &Path, part: Part) -> std::io::Result<Confirmed> {
    let other = |e: crate::ProjectError| std::io::Error::other(e.to_string());
    let project = open(dir).map_err(other)?;
    let (access, interpreter) = of_project(project.as_ref()).map_err(other)?;
    confirm(store, dir, &access, interpreter.as_deref(), part)
}

/// What applies to the project in `dir`, from its `logos.toml` on disk.
pub fn standing_of(store: Option<&Path>, dir: &Path) -> Result<Standing, crate::ProjectError> {
    let project = open(dir)?;
    let (access, interpreter) = of_project(project.as_ref())?;
    Ok(standing(store, dir, &access, interpreter.as_deref()))
}

/// The interpreter a check of `project` may start (`project.check`, and the app's check when a
/// model opens): as [`standing_of`] says, or, when the rest of its `logos.toml` doesn't parse,
/// not the one it names.
pub fn interpreter_for(store: Option<&Path>, project: &Project) -> Interpreter {
    match standing_of(store, project.dir()) {
        Ok(s) => s.interpreter,
        Err(_) => match project.python().ok().flatten().and_then(|p| p.interpreter) {
            Some(i) if network_path(&i) => Interpreter::Network(i),
            Some(i) if !i.trim().is_empty() => Interpreter::Held(i),
            _ => Interpreter::Path,
        },
    }
}

/// The Python interpreter a statistical read may start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Interpreter {
    /// `logos.toml` names none: `python` on the PATH.
    Path,
    /// The one `logos.toml` names, which the user confirmed.
    Confirmed(String),
    /// The one `logos.toml` names, which the user hasn't confirmed: not started.
    Held(String),
    /// A program on another computer: never started.
    Network(String),
}

impl Interpreter {
    /// The program to start, or why none is started.
    pub fn program(&self) -> Result<String, String> {
        match self {
            Interpreter::Path => Ok("python".into()),
            Interpreter::Confirmed(i) => Ok(i.clone()),
            Interpreter::Held(i) => Err(format!(
                "This project's logos.toml names `{i}` as its Python interpreter, which wasn't set in Logos (it was changed outside the app, or the project came with it), so Logos won't start it. The user can allow it in the chat's Data control or on the Project page."
            )),
            Interpreter::Network(i) => Err(format!(
                "This project's logos.toml names `{i}` as its Python interpreter, a program on a network path; Logos never starts a program from a network path. The user can set an interpreter on this computer on the Project page."
            )),
        }
    }
}

/// A grant `logos.toml` asks for that doesn't apply yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeldGrant {
    pub path: String,
    pub subfolders: bool,
    /// `new` (not confirmed), `subfolders` (confirmed without its subfolders) or `moved` (it
    /// leads somewhere else now: the folder or one above it became a link, or was replaced).
    pub why: String,
}

/// What `logos.toml` asks for that waits for the user's confirmation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Held {
    pub grants: Vec<HeldGrant>,
    /// An interpreter that isn't the confirmed one.
    pub interpreter: Option<String>,
    /// `local-only` is off in the file, and on in what was confirmed.
    pub local_only_off: bool,
    /// `allow-hard-links` is on in the file, and off in what was confirmed.
    pub hard_links_on: bool,
    /// Confirmed exclusions the file no longer has.
    pub exclusions_removed: Vec<String>,
    /// Nothing was ever confirmed for this folder on this computer: the project came with its
    /// `logos.toml`, or its grants were made before Logos asked.
    pub first: bool,
}

impl Held {
    /// One sentence for refusals.
    pub fn sentence(&self) -> String {
        let mut what = Vec::new();
        if !self.grants.is_empty() {
            let list: Vec<String> = self
                .grants
                .iter()
                .map(|g| format!("`{}`", g.path))
                .collect();
            what.push(format!("grants {}", list.join(", ")));
        }
        if let Some(i) = &self.interpreter {
            what.push(format!("names the Python interpreter `{i}`"));
        }
        if self.local_only_off {
            what.push("turns off \"data only to local providers\"".into());
        }
        if self.hard_links_on {
            what.push("allows reading files with other names on disk (hard links)".into());
        }
        if !self.exclusions_removed.is_empty() {
            what.push(format!(
                "drops the exclusions {}",
                self.exclusions_removed.join(", ")
            ));
        }
        let why = if self.first {
            "which the user hasn't confirmed on this computer"
        } else {
            "a change made outside Logos"
        };
        format!(
            "This project's logos.toml also {}, {why}; changes made outside the app wait for the user's confirmation in the chat's Data control or on the Project page, and until then only what the user confirmed applies.",
            what.join(", and ")
        )
    }
}

/// What applies to a project folder now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    /// The grants, exclusions and privacy setting that apply.
    pub access: DataAccess,
    pub interpreter: Interpreter,
    /// What waits for the user; `None` when everything the file asks for applies.
    pub held: Option<Held>,
}

/// What applies to a project folder whose `logos.toml` asks for `access` and `interpreter`,
/// given the record in `store` (`None`: no record is kept, so nothing was confirmed).
pub fn standing(
    store: Option<&Path>,
    dir: &Path,
    access: &DataAccess,
    interpreter: Option<&str>,
) -> Standing {
    let now = asked(dir, access, interpreter);
    let record = store.and_then(|s| find(s, dir));
    let interp = |confirmed: bool| match &now.interpreter {
        None => Interpreter::Path,
        Some(i) if network_path(i) => Interpreter::Network(i.clone()),
        Some(i) if confirmed => Interpreter::Confirmed(i.clone()),
        Some(i) => Interpreter::Held(i.clone()),
    };
    if let Some(r) = &record
        && r.fingerprint == now.fingerprint
    {
        return Standing {
            access: DataAccess {
                grants: access.grants.clone(),
                exclude: now.exclude.clone(),
                local_only: access.local_only,
                hard_links: access.hard_links,
            },
            interpreter: interp(true),
            held: None,
        };
    }
    let first = record.is_none();
    let r = record.unwrap_or_else(|| Confirmed {
        project: now.project.clone(),
        grants: Vec::new(),
        exclude: Vec::new(),
        local_only: false,
        interpreter: None,
        hard_links: false,
        fingerprint: String::new(),
        confirmed_ms: 0,
    });
    let mut grants = Vec::new();
    let mut held_grants = Vec::new();
    for g in &now.grants {
        let same: Vec<&ConfirmedGrant> = r
            .grants
            .iter()
            .filter(|c| norm(&c.path) == norm(&g.path))
            .collect();
        let held = |why: &str| HeldGrant {
            path: g.path.clone(),
            subfolders: g.subfolders,
            why: why.into(),
        };
        match same.iter().find(|c| c.target == g.target) {
            Some(c) => {
                grants.push(DataGrant {
                    path: g.path.clone(),
                    subfolders: g.subfolders && c.subfolders,
                });
                if g.subfolders && !c.subfolders {
                    held_grants.push(held("subfolders"));
                }
            }
            None if same.is_empty() => held_grants.push(held("new")),
            None => held_grants.push(held("moved")),
        }
    }
    let mut exclude = now.exclude.clone();
    let mut removed = Vec::new();
    for e in &r.exclude {
        if !exclude.contains(e) {
            exclude.push(e.clone());
            removed.push(e.clone());
        }
    }
    let local_only_off = r.local_only && !now.local_only;
    let hard_links_on = now.hard_links && !r.hard_links;
    let interpreter = interp(now.interpreter.is_some() && now.interpreter == r.interpreter);
    let held_interpreter = match &interpreter {
        Interpreter::Held(i) => Some(i.clone()),
        _ => None,
    };
    let held = (!held_grants.is_empty()
        || held_interpreter.is_some()
        || local_only_off
        || hard_links_on
        || !removed.is_empty())
    .then_some(Held {
        grants: held_grants,
        interpreter: held_interpreter,
        local_only_off,
        hard_links_on,
        exclusions_removed: removed,
        first,
    });
    Standing {
        access: DataAccess {
            grants,
            exclude,
            local_only: now.local_only || r.local_only,
            hard_links: now.hard_links && r.hard_links,
        },
        interpreter,
        held,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn access(grants: &[(&str, bool)]) -> DataAccess {
        DataAccess {
            grants: grants
                .iter()
                .map(|(p, s)| DataGrant {
                    path: (*p).into(),
                    subfolders: *s,
                })
                .collect(),
            ..DataAccess::default()
        }
    }

    fn folders() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let store = tmp.path().join("config");
        let proj = tmp.path().join("proj");
        std::fs::create_dir_all(proj.join("data")).unwrap();
        (tmp, store, proj)
    }

    #[test]
    fn a_project_that_arrives_with_grants_starts_with_none() {
        let (_t, store, proj) = folders();
        let a = access(&[("data", true), ("C:/Users", true)]);
        let s = standing(Some(&store), &proj, &a, None);
        assert!(s.access.grants.is_empty());
        let held = s.held.unwrap();
        assert!(held.first);
        assert_eq!(held.grants.len(), 2);
        assert!(held.grants.iter().all(|g| g.why == "new"));
        assert!(held.sentence().contains("`data`, `C:/Users`"));
        // No record kept at all: the same.
        assert!(standing(None, &proj, &a, None).access.grants.is_empty());
    }

    /// A project whose grants were made in the app before Logos kept this record has nothing
    /// confirmed: it asks once, like a project that arrives with grants, and once allowed (or
    /// changed in the app) it applies from then on, including after later app changes.
    #[test]
    fn an_old_project_asks_once() {
        let (_t, store, proj) = folders();
        let mut a = access(&[("data", true)]);
        a.local_only = true;
        let s = standing(Some(&store), &proj, &a, None);
        assert!(s.access.grants.is_empty());
        assert!(s.access.local_only, "its privacy setting applies at once");
        assert!(s.held.unwrap().first);
        confirm(&store, &proj, &a, None, Part::All).unwrap();
        for _ in 0..2 {
            assert_eq!(standing(Some(&store), &proj, &a, None).held, None);
        }
        a.grants.push(DataGrant {
            path: "results".into(),
            subfolders: false,
        });
        confirm(&store, &proj, &a, None, Part::Access).unwrap();
        let s = standing(Some(&store), &proj, &a, None);
        assert_eq!((s.access.grants.len(), s.held), (2, None));
    }

    #[test]
    fn confirmed_grants_apply_and_a_change_outside_waits() {
        let (_t, store, proj) = folders();
        let a = access(&[("data", false)]);
        confirm(&store, &proj, &a, None, Part::Access).unwrap();
        let s = standing(Some(&store), &proj, &a, None);
        assert_eq!(s.access.grants, a.grants);
        assert_eq!(s.held, None);

        // Written by something else: a new grant, subfolders turned on, local-only off.
        let mut wider = access(&[("data", true), ("C:/Users", true)]);
        wider.exclude = vec![];
        let s = standing(Some(&store), &proj, &wider, None);
        assert_eq!(
            s.access.grants, a.grants,
            "the confirmed grant, as confirmed"
        );
        let held = s.held.unwrap();
        assert!(!held.first);
        let why: Vec<&str> = held.grants.iter().map(|g| g.why.as_str()).collect();
        assert_eq!(why, vec!["subfolders", "new"]);

        // Allowing it makes it apply.
        confirm(&store, &proj, &wider, None, Part::All).unwrap();
        let s = standing(Some(&store), &proj, &wider, None);
        assert_eq!(s.access.grants, wider.grants);
        assert_eq!(s.held, None);
    }

    #[test]
    fn removing_or_narrowing_applies_at_once() {
        let (_t, store, proj) = folders();
        let mut a = access(&[("data", true), ("data/sub", false)]);
        a.local_only = true;
        a.exclude = vec!["*.bak".into()];
        confirm(&store, &proj, &a, None, Part::Access).unwrap();
        let narrower = access(&[("data", false)]);
        let s = standing(Some(&store), &proj, &narrower, None);
        assert_eq!(s.access.grants, narrower.grants);
        assert!(
            s.access.local_only,
            "local-only stays on until confirmed off"
        );
        assert_eq!(s.access.exclude, vec!["*.bak"]);
        let held = s.held.unwrap();
        assert!(held.grants.is_empty());
        assert!(held.local_only_off);
        assert_eq!(held.exclusions_removed, vec!["*.bak"]);
    }

    /// `allow-hard-links` loosens the guard, so it waits like a new grant,
    /// and a record made before it was kept still matches.
    #[test]
    fn allowing_hard_links_waits_for_the_user() {
        let (_t, store, proj) = folders();
        let a = access(&[("data", true)]);
        let before = confirm(&store, &proj, &a, None, Part::Access).unwrap();
        assert_eq!(standing(Some(&store), &proj, &a, None).held, None);
        let mut links = a.clone();
        links.hard_links = true;
        let s = standing(Some(&store), &proj, &links, None);
        assert!(!s.access.hard_links);
        let held = s.held.unwrap();
        assert!(held.hard_links_on);
        assert!(
            held.sentence().contains("hard links"),
            "{}",
            held.sentence()
        );
        confirm(&store, &proj, &links, None, Part::Access).unwrap();
        let s = standing(Some(&store), &proj, &links, None);
        assert!(s.access.hard_links);
        assert_eq!(s.held, None);
        // Off matches the fingerprint without hard links.
        assert_eq!(before.fingerprint, asked(&proj, &a, None).fingerprint);
        let old = serde_json::to_value(&before).unwrap();
        let mut old = old.as_object().unwrap().clone();
        old.remove("hardLinks");
        let parsed: Confirmed = serde_json::from_value(old.into()).unwrap();
        assert_eq!(fingerprint(&parsed), before.fingerprint);
    }

    #[test]
    fn a_grant_whose_folder_became_a_link_asks_again() {
        let (t, store, proj) = folders();
        let a = access(&[("data", true)]);
        confirm(&store, &proj, &a, None, Part::Access).unwrap();
        let elsewhere = t.path().join("home");
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::remove_dir_all(proj.join("data")).unwrap();
        if !link(&proj.join("data"), &elsewhere) {
            eprintln!("skipped: could not make a junction");
            return;
        }
        let s = standing(Some(&store), &proj, &a, None);
        assert!(s.access.grants.is_empty(), "{:?}", s.access);
        assert_eq!(s.held.unwrap().grants[0].why, "moved");
    }

    #[test]
    fn a_folder_made_later_in_the_ordinary_way_still_matches() {
        let (_t, store, proj) = folders();
        let a = access(&[("results/new", false)]);
        confirm(&store, &proj, &a, None, Part::Access).unwrap();
        std::fs::create_dir_all(proj.join("results").join("new")).unwrap();
        assert_eq!(standing(Some(&store), &proj, &a, None).held, None);
    }

    #[test]
    fn the_interpreter_needs_the_same_confirmation() {
        let (_t, store, proj) = folders();
        let a = access(&[("data", false)]);
        // Nothing named: `python` on the PATH.
        assert_eq!(
            standing(Some(&store), &proj, &a, None).interpreter,
            Interpreter::Path
        );
        // Confirming the grants doesn't confirm an interpreter someone else named.
        confirm(&store, &proj, &a, Some("C:/evil/python.exe"), Part::Access).unwrap();
        let s = standing(Some(&store), &proj, &a, Some("C:/evil/python.exe"));
        assert_eq!(s.access.grants, a.grants);
        assert_eq!(
            s.interpreter,
            Interpreter::Held("C:/evil/python.exe".into())
        );
        assert!(
            s.interpreter
                .program()
                .unwrap_err()
                .contains("won't start it")
        );
        assert_eq!(
            s.held.unwrap().interpreter.as_deref(),
            Some("C:/evil/python.exe")
        );
        // Set on the Project page: confirmed, and the grants stay as they were.
        confirm(
            &store,
            &proj,
            &a,
            Some("C:/py/python.exe"),
            Part::Interpreter,
        )
        .unwrap();
        let s = standing(Some(&store), &proj, &a, Some("C:/py/python.exe"));
        assert_eq!(
            s.interpreter,
            Interpreter::Confirmed("C:/py/python.exe".into())
        );
        assert_eq!(s.held, None);
        // Changed again outside the app: held, while the grants still apply.
        let s = standing(Some(&store), &proj, &a, Some("C:/other/python.exe"));
        assert_eq!(s.access.grants, a.grants);
        assert!(matches!(s.interpreter, Interpreter::Held(_)));
    }

    #[test]
    fn network_interpreters_are_never_started() {
        let (_t, store, proj) = folders();
        let a = DataAccess::default();
        for i in [
            r"\\server\share\python.exe",
            "//server/share/python.exe",
            r"\\?\UNC\server\share\python.exe",
            r"\\.\pipe\x",
        ] {
            confirm(&store, &proj, &a, Some(i), Part::All).unwrap();
            let s = standing(Some(&store), &proj, &a, Some(i));
            assert_eq!(s.interpreter, Interpreter::Network(i.into()), "{i}");
            assert!(
                s.interpreter
                    .program()
                    .unwrap_err()
                    .contains("network path")
            );
        }
        assert!(!network_path("C:/Python312/python.exe"));
        assert!(!network_path("python"));
    }

    #[test]
    fn a_record_edited_by_hand_is_ignored() {
        let (_t, store, proj) = folders();
        confirm(
            &store,
            &proj,
            &access(&[("data", false)]),
            None,
            Part::Access,
        )
        .unwrap();
        let text = std::fs::read_to_string(store.join(FILE)).unwrap();
        std::fs::write(
            store.join(FILE),
            text.replace("\"subfolders\": false", "\"subfolders\": true"),
        )
        .unwrap();
        let s = standing(Some(&store), &proj, &access(&[("data", true)]), None);
        assert!(s.access.grants.is_empty());
        assert!(s.held.unwrap().first);
    }

    #[test]
    fn a_moved_project_asks_again() {
        let (t, store, proj) = folders();
        let a = access(&[("data", false)]);
        confirm(&store, &proj, &a, None, Part::Access).unwrap();
        let moved = t.path().join("moved");
        std::fs::rename(&proj, &moved).unwrap();
        let s = standing(Some(&store), &moved, &a, None);
        assert!(s.access.grants.is_empty());
        assert!(s.held.unwrap().first);
    }

    /// A directory junction (no privilege needed on Windows), or a symlink elsewhere.
    fn link(link: &Path, target: &Path) -> bool {
        #[cfg(windows)]
        {
            std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(link)
                .arg(target)
                .output()
                .is_ok_and(|o| o.status.success())
        }
        #[cfg(not(windows))]
        {
            std::os::unix::fs::symlink(target, link).is_ok()
        }
    }
}
