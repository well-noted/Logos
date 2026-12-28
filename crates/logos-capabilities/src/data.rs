//! Selective access to a project's data: the path guard over the
//! grants in `logos.toml`'s `[data.access]`, and the read-only `data.*` capabilities.
//!
//! A grant is the user's standing consent to reads under it, nothing else: the approval
//! policy is not changed, nothing here writes or deletes, and a path outside every grant (or
//! excluded inside one) is refused with the rule and the grant that would allow it, never
//! asked about.
//!
//! The guard works on canonical paths, resolved by the file system at the time of each check,
//! so `..`, links and junctions, 8.3 short names and case differences all come down to the
//! file's real location; paths that Windows treats specially (UNC and device paths, device
//! names, alternate data streams, trailing dots and spaces) are refused before that. Every
//! read checks its grant again, opens the file without following a link in its last
//! component, and checks the path once more after reading.

use std::io::Read;
use std::path::{Component, Path, PathBuf};

use logos_project::access::DataAccess;
use logos_project::{PROJECT_FILE, Project};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::activity::{ActivityEntry, Outcome};
use crate::{CallError, Capability, Category, Channel, Context, ErrorKind};

/// Why a path was refused: the rule, and a message for the assistant and the user that says
/// which grant would allow it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Refusal {
    /// `path` (a path form that is never read), `outside` (no grant covers it), `subfolder`
    /// (its grant leaves out subfolders), `excluded`, `missing`, `size`, `hard-link` (the file
    /// has other names on disk, which the project doesn't allow), `local-only` (the project's
    /// data may go only to providers on this computer, and this session's may not be), or
    /// `python` (the project's interpreter is not started: unconfirmed, or on a network path).
    pub rule: String,
    pub message: String,
}

fn refusal(rule: &str, message: impl Into<String>) -> Refusal {
    Refusal {
        rule: rule.into(),
        message: message.into(),
    }
}

/// A path the guard allowed, for reading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Allowed {
    /// Canonical.
    pub path: PathBuf,
    /// As the user sees it: relative to the project with `/`, or absolute.
    pub shown: String,
    pub size: u64,
}

/// One grant, resolved.
#[derive(Debug, Clone)]
struct Granted {
    shown: String,
    /// As given, made absolute against the project folder as given, for deciding without the
    /// file system whether a path is under it.
    given: PathBuf,
    /// Canonical; `None` when the location doesn't exist now.
    path: Option<PathBuf>,
    subfolders: bool,
}

/// The guard for one project's grants, as `logos.toml` says now. Make a new one for every
/// call: grants are checked at read time.
#[derive(Debug, Clone)]
pub struct Guard {
    project: PathBuf,
    grants: Vec<Granted>,
    exclude: Vec<String>,
    secret: Vec<PathBuf>,
    max_read: u64,
    /// Files with more than one name (hard links) are read (`allow-hard-links`).
    hard_links: bool,
    /// What `logos.toml` asks for that waits for the user's confirmation, for refusals.
    held: Option<String>,
}

/// A path for people: without Windows' `\\?\` prefix.
pub fn display(p: &Path) -> String {
    let s = p.to_string_lossy();
    let s = s
        .strip_prefix(r"\\?\UNC\")
        .map(|r| format!(r"\\{r}"))
        .unwrap_or_else(|| s.strip_prefix(r"\\?\").unwrap_or(&s).to_owned());
    s.replace('\\', "/")
}

/// Windows device names: never files, whatever the folder or extension.
fn is_device_name(component: &str) -> bool {
    let base = component.split('.').next().unwrap_or("");
    let base = base.trim_end_matches([' ', '.']).to_ascii_uppercase();
    if matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$"
    ) {
        return true;
    }
    let mut chars = base.chars();
    let head: String = chars.by_ref().take(3).collect();
    let rest: String = chars.collect();
    (head == "COM" || head == "LPT")
        && rest.chars().count() == 1
        && rest
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '\u{b9}' | '\u{b2}' | '\u{b3}'))
}

/// Why a path as given is never read, before it touches the file system.
fn unsafe_form(p: &str) -> Option<String> {
    if p.trim().is_empty() {
        return Some("an empty path".into());
    }
    if p.contains('\0') {
        return Some("a path with a NUL character".into());
    }
    if p.starts_with(r"\\") || p.starts_with("//") || p.starts_with(r"\/") || p.starts_with(r"/\") {
        return Some("a network (UNC) or device path".into());
    }
    if cfg!(windows) && (p.starts_with('/') || p.starts_with('\\')) {
        return Some("a path from the root of the current drive (give the drive letter)".into());
    }
    let parts: Vec<&str> = p.split(['/', '\\']).collect();
    for (i, c) in parts.iter().enumerate() {
        if *c == ".." {
            return Some("a path with `..` (give the path inside the granted folder)".into());
        }
        if c.is_empty() || *c == "." {
            continue;
        }
        let drive = i == 0
            && c.len() == 2
            && c.as_bytes()[0].is_ascii_alphabetic()
            && c.as_bytes()[1] == b':'
            && parts.len() > 1;
        if c.contains(':') && !drive {
            return Some(
                "a path with `:` (alternate data streams and drive-relative paths are not read)"
                    .into(),
            );
        }
        if c.ends_with('.') || c.ends_with(' ') {
            return Some("a name that ends in a dot or a space".into());
        }
        if is_device_name(c) {
            return Some(format!("`{c}`, a Windows device name"));
        }
    }
    None
}

/// `**` (any characters, `/` included; `**/` also matches no folder), `*` (any characters but
/// `/`) and `?` (one character), without regard to case.
fn glob(pattern: &str, text: &str) -> bool {
    fn go(p: &[char], t: &[char]) -> bool {
        match p.first() {
            None => t.is_empty(),
            Some('*') if p.get(1) == Some(&'*') => {
                let rest = &p[2..];
                (rest.first() == Some(&'/') && go(&rest[1..], t))
                    || (0..=t.len()).any(|i| go(rest, &t[i..]))
            }
            Some('*') => (0..=t.len())
                .take_while(|&i| i == 0 || t[i - 1] != '/')
                .any(|i| go(&p[1..], &t[i..])),
            Some('?') => !t.is_empty() && t[0] != '/' && go(&p[1..], &t[1..]),
            Some(c) => t.first() == Some(c) && go(&p[1..], &t[1..]),
        }
    }
    let pattern = pattern.replace('\\', "/");
    let p: Vec<char> = pattern
        .trim_end_matches('/')
        .to_lowercase()
        .chars()
        .collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    go(&p, &t)
}

/// Folders never read through a grant, wherever they are: version control, and
/// the folders programs keep keys and tokens in. Two names are a folder inside another.
const DEFAULT_FOLDERS: &[&str] = &[
    ".git",
    ".ssh",
    ".aws",
    ".azure",
    ".gnupg",
    ".docker",
    ".kube",
    ".config/gcloud",
    ".config/gh",
    ".config/rclone",
];

/// File (or folder) names never read through a grant: Logos's secret files, keys,
/// certificates, password stores and the files programs keep tokens and passwords in.
const DEFAULT_NAMES: &[&str] = &[
    "secrets*",
    "*.key",
    ".env*",
    "*.pem",
    "*.p12",
    "*.pfx",
    "*.kdbx",
    "id_rsa*",
    "id_ed25519*",
    "id_ecdsa*",
    "id_dsa*",
    "*credentials*",
    "client_secret*",
    "token.json",
    ".netrc",
    "_netrc",
    ".npmrc",
    ".pypirc",
    ".pgpass",
    ".git-credentials",
];

/// What is never read through a grant, for the user to see.
pub const DEFAULT_EXCLUSIONS: &[&str] = &[
    "`.git` folders",
    "folders of keys and tokens: `.ssh`, `.aws`, `.azure`, `.gnupg`, `.docker`, `.kube`, `.config/gcloud`, `.config/gh`, `.config/rclone`",
    "files named `secrets*`",
    "`.env*` files",
    "keys and certificates: `*.key`, `*.pem`, `*.p12`, `*.pfx`, `id_rsa*`, `id_ed25519*`, `id_ecdsa*`, `id_dsa*`",
    "password and token files: `*credentials*`, `client_secret*`, `token.json`, `*.kdbx`, `.netrc`, `.npmrc`, `.pypirc`, `.pgpass`, `.git-credentials`",
    "files marked `secret = true` in logos.toml",
    "files with other names on disk (hard links), unless the project allows them",
    "files over 25 MB (listed, not read)",
];

/// Whether a path (its names, outermost first) is excluded by default, and by which rule: a
/// default folder anywhere on it, or a default name for any of its parts.
fn default_excluded(parts: &[String]) -> Option<String> {
    for (i, part) in parts.iter().enumerate() {
        for f in DEFAULT_FOLDERS {
            let names: Vec<&str> = f.split('/').collect();
            let here = parts
                .get(i..i + names.len())
                .is_some_and(|w| w.iter().zip(&names).all(|(a, b)| a.to_lowercase() == *b));
            if here {
                return Some(format!("`{f}` folders"));
            }
        }
        if let Some(n) = DEFAULT_NAMES.iter().find(|n| glob(n, part)) {
            return Some(format!("files named `{n}`"));
        }
    }
    None
}

/// `/`-separated text of a relative path.
fn rel_text(p: &Path) -> String {
    p.components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

impl Guard {
    /// The guard for a project folder's grants. `secret_files` are `[[files]]` paths marked
    /// secret; `max_read` is the largest file a read returns.
    pub fn new(
        project: &Path,
        access: &DataAccess,
        secret_files: &[String],
        max_read: u64,
    ) -> Guard {
        let given = project.to_path_buf();
        let project = std::fs::canonicalize(project).unwrap_or_else(|_| project.to_path_buf());
        let against = |base: &Path, p: &str| {
            let raw = Path::new(p);
            if raw.is_absolute() {
                raw.to_path_buf()
            } else {
                base.join(raw)
            }
        };
        let resolve = |p: &str| against(&project, p);
        let grants = access
            .grants
            .iter()
            .map(|g| Granted {
                shown: g.path.clone(),
                given: against(&given, &g.path),
                path: if unsafe_form(&g.path).is_some() {
                    None
                } else {
                    std::fs::canonicalize(resolve(&g.path)).ok()
                },
                subfolders: g.subfolders,
            })
            .collect();
        let secret = secret_files
            .iter()
            .filter_map(|s| std::fs::canonicalize(resolve(s)).ok())
            .collect();
        Guard {
            project,
            grants,
            exclude: access.exclude.clone(),
            secret,
            max_read,
            hard_links: access.hard_links,
            held: None,
        }
    }

    /// The same guard with another read limit (derived data's sources).
    pub fn reading_at_most(mut self, max_read: u64) -> Guard {
        self.max_read = max_read;
        self
    }

    /// Says in refusals what `logos.toml` asks for that doesn't apply yet.
    pub fn holding(mut self, held: Option<String>) -> Guard {
        self.held = held;
        self
    }

    /// A refusal's message, with what waits for the user's confirmation.
    fn with_held(&self, message: String) -> String {
        match &self.held {
            Some(h) => format!("{message} {h}"),
            None => message,
        }
    }

    /// The granted locations, as `logos.toml` gives them.
    pub fn granted(&self) -> Vec<String> {
        self.grants.iter().map(|g| g.shown.clone()).collect()
    }

    /// A canonical path as the user sees it.
    fn shown(&self, p: &Path) -> String {
        match p.strip_prefix(&self.project) {
            Ok(rel) if rel.as_os_str().is_empty() => ".".into(),
            Ok(rel) => rel_text(rel),
            Err(_) => display(p),
        }
    }

    /// The grant that would allow `p` (its folder), for a refusal.
    fn would_allow(&self, p: &Path) -> String {
        let folder = match p.parent() {
            Some(d) if d == self.project => {
                format!("the project folder `{}`", display(&self.project))
            }
            Some(d) => format!("the folder `{}`", self.shown(d)),
            None => "its folder".into(),
        };
        format!(
            "Granting {folder} (or the file) would allow it; the user can add a grant from the chat's Data control or the Project page. The assistant can't grant access itself."
        )
    }

    /// Whether a requested path may be read, and the file it is.
    pub fn check(&self, requested: &str) -> Result<Allowed, Refusal> {
        if let Some(why) = unsafe_form(requested) {
            return Err(refusal(
                "path",
                format!("`{requested}` is not read: {why}."),
            ));
        }
        let raw = Path::new(requested);
        let full = if raw.is_absolute() {
            raw.to_path_buf()
        } else {
            self.project.join(raw)
        };
        if self.lexically_granted(&full) {
            return self.check_full(&full, requested);
        }
        // Under no grant as written: refused the same way whether or not it
        // exists, and named as asked. An 8.3 short name or a link that leads into a grant is
        // still judged where it leads.
        match self.check_full(&full, requested) {
            Ok(a) => Ok(a),
            Err(r) if r.rule == "excluded" || r.rule == "subfolder" => Err(r),
            Err(_) => Err(self.outside(requested, &full)),
        }
    }

    /// Whether a path, as written, is under a grant as given or as resolved, without asking the
    /// file system. Case is ignored, so this errs toward checking further.
    fn lexically_granted(&self, full: &Path) -> bool {
        fn key(p: &Path) -> String {
            let s = display(p).to_lowercase();
            let parts: Vec<&str> = s
                .split('/')
                .filter(|c| *c != "." && !c.is_empty())
                .collect();
            parts.join("/")
        }
        let f = key(full);
        let under = |g: &Path| {
            let g = key(g);
            !g.is_empty() && (f == g || f.starts_with(&format!("{g}/")))
        };
        self.grants
            .iter()
            .any(|g| under(&g.given) || g.path.as_deref().is_some_and(under))
    }

    /// Whether a canonical path is in a granted location (subfolders or not).
    fn under_grant(&self, target: &Path) -> bool {
        self.grants
            .iter()
            .filter_map(|g| g.path.as_deref())
            .any(|root| target.starts_with(root))
    }

    /// The refusal of a path outside every grant, naming it as it was asked for, never what
    /// the file system resolves it to.
    fn outside(&self, requested: &str, full: &Path) -> Refusal {
        if self.grants.is_empty() {
            return refusal(
                "outside",
                self.with_held(format!(
                    "`{requested}` is outside the granted data: no data locations are granted for this project. {}",
                    self.would_allow(full)
                )),
            );
        }
        let list: Vec<String> = self
            .grants
            .iter()
            .map(|g| format!("`{}`", g.shown))
            .collect();
        refusal(
            "outside",
            self.with_held(format!(
                "`{requested}` is outside the granted data ({}). {}",
                list.join(", "),
                self.would_allow(full)
            )),
        )
    }

    /// The checks after the path's form: where the file system says it is, against the grants
    /// and the exclusions.
    fn check_full(&self, full: &Path, requested: &str) -> Result<Allowed, Refusal> {
        let target = match std::fs::canonicalize(full) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // Missing inside a grant; outside, a missing path is refused like any other.
                let nearest = PathBuf::from(logos_project::confirmed::resolve(full));
                if self.under_grant(&nearest) {
                    return Err(refusal("missing", format!("`{requested}` does not exist.")));
                }
                return Err(self.outside(requested, full));
            }
            Err(e) => {
                return Err(refusal(
                    "path",
                    format!("`{requested}` can't be read: {e}."),
                ));
            }
        };
        let shown = self.shown(&target);
        if self.grants.is_empty() {
            return Err(self.outside(requested, full));
        }
        let mut in_subfolder: Option<&Granted> = None;
        let mut matched: Option<(&Granted, PathBuf)> = None;
        for g in &self.grants {
            let Some(root) = &g.path else { continue };
            if &target == root {
                matched = Some((g, PathBuf::new()));
                break;
            }
            if let Ok(rel) = target.strip_prefix(root) {
                if g.subfolders || rel.components().count() == 1 {
                    matched = Some((g, rel.to_path_buf()));
                    break;
                }
                in_subfolder.get_or_insert(g);
            }
        }
        let Some((_, rel)) = matched else {
            if let Some(g) = in_subfolder {
                return Err(refusal(
                    "subfolder",
                    format!(
                        "`{shown}` is in a subfolder of the granted folder `{}`, and that grant doesn't include subfolders. Turning on subfolders for `{}` would allow it; only the user can.",
                        g.shown, g.shown
                    ),
                ));
            }
            // Named as asked: where a link in the grant leads is not said.
            return Err(self.outside(requested, full));
        };
        let meta = std::fs::metadata(&target)
            .map_err(|e| refusal("path", format!("`{shown}` can't be read: {e}.")))?;
        if meta.is_dir() {
            return Err(refusal(
                "path",
                format!("`{shown}` is a folder; data.list lists what is in it."),
            ));
        }
        if let Some(why) = self.excluded(&target, &rel) {
            return Err(refusal(
                "excluded",
                format!("`{shown}` is excluded from data access ({why}), even inside a grant."),
            ));
        }
        Ok(Allowed {
            path: target,
            shown,
            size: meta.len(),
        })
    }

    /// Why a file or folder inside a grant (`rel` inside it) is excluded, if it is. A pattern
    /// that matches a folder excludes everything under it, as in `.gitignore`:
    /// each pattern is matched against the name of every part of the path, and against every
    /// leading part of the path inside the grant and inside the project (`raw`, `raw/2025`).
    fn excluded(&self, target: &Path, rel: &Path) -> Option<String> {
        fn parts(p: &Path) -> Vec<String> {
            p.components()
                .filter_map(|c| match c {
                    Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
                    _ => None,
                })
                .collect()
        }
        let in_grant = parts(rel);
        let in_project = target
            .strip_prefix(&self.project)
            .map(parts)
            .unwrap_or_default();
        // The names the defaults look at: the path inside the project, or for a grant outside
        // it, the granted location's own name and the path inside it.
        let names = if in_project.is_empty() {
            let mut n: Vec<String> = target
                .ancestors()
                .nth(in_grant.len())
                .and_then(Path::file_name)
                .map(|n| vec![n.to_string_lossy().into_owned()])
                .unwrap_or_default();
            n.extend(in_grant.iter().cloned());
            n
        } else {
            in_project.clone()
        };
        if let Some(why) = default_excluded(&names) {
            return Some(why);
        }
        if self.secret.iter().any(|s| s == target) {
            return Some("marked secret in logos.toml".into());
        }
        let mut candidates: Vec<String> = names.clone();
        for list in [&in_grant, &in_project] {
            for i in 2..=list.len() {
                candidates.push(list[..i].join("/"));
            }
        }
        for p in &self.exclude {
            if candidates.iter().any(|c| glob(p, c)) {
                return Some(format!("the project's exclusion `{p}`"));
            }
        }
        None
    }

    /// Reads an allowed file: its grant checked again now, the file opened without following
    /// a link in its last component, at most the read limit, and the path checked once more.
    pub fn read(&self, allowed: &Allowed) -> Result<Vec<u8>, Refusal> {
        let again = self.check_full(&allowed.path, &allowed.shown)?;
        if again.path != allowed.path {
            return Err(refusal(
                "outside",
                format!(
                    "`{}` changed since it was checked; read it again.",
                    allowed.shown
                ),
            ));
        }
        if again.size > self.max_read {
            return Err(refusal(
                "size",
                format!(
                    "`{}` is {} bytes, over the {} byte limit for a read; it can be listed but not read.",
                    again.shown, again.size, self.max_read
                ),
            ));
        }
        let mut file = open_no_follow(&again.path)
            .map_err(|e| refusal("path", format!("`{}` can't be opened: {e}.", again.shown)))?;
        let link = file
            .metadata()
            .map(|m| m.file_type().is_symlink() || !m.is_file())
            .unwrap_or(true);
        if link {
            return Err(refusal(
                "outside",
                format!(
                    "`{}` became a link while it was being read; it was not read.",
                    again.shown
                ),
            ));
        }
        // Where the opened file really is: a folder on the way swapped for a junction between
        // the check and the open is caught here, before anything is read.
        #[cfg(windows)]
        if opened_path(&file).map_or(true, |p| p != again.path) {
            return Err(refusal(
                "outside",
                format!(
                    "`{}` changed while it was being opened; it was not read.",
                    again.shown
                ),
            ));
        }
        // A hard link is the same file under another name, perhaps outside the grant or an
        // excluded one, and nothing in its path shows it.
        if !self.hard_links && link_count(&file).map_or(true, |n| n > 1) {
            return Err(refusal(
                "hard-link",
                format!(
                    "`{}` has other names on disk (hard links), so it may be a file outside the grant or an excluded one; it was not read. If this folder uses hard links on purpose, the user can allow them with `allow-hard-links = true` in logos.toml's [data.access].",
                    again.shown
                ),
            ));
        }
        let mut bytes = Vec::new();
        (&mut file)
            .take(self.max_read + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| refusal("path", format!("`{}` can't be read: {e}.", again.shown)))?;
        if bytes.len() as u64 > self.max_read {
            return Err(refusal(
                "size",
                format!(
                    "`{}` grew past the read limit while it was read.",
                    again.shown
                ),
            ));
        }
        let after = self.check_full(&again.path, &again.shown)?;
        if after.path != again.path {
            return Err(refusal(
                "outside",
                format!(
                    "`{}` changed while it was read; it was not used.",
                    again.shown
                ),
            ));
        }
        Ok(bytes)
    }

    /// The files a dataset is read with that exist (a shapefile's `.dbf`, `.shx`, `.prj` and
    /// `.cpg`, a grid's `.prj`), each checked and read like the dataset itself, with its own
    /// rule when it is refused. Returned by extension: those the reader uses.
    pub fn sidecars(&self, allowed: &Allowed) -> Result<Vec<(String, Vec<u8>)>, Refusal> {
        let ext = allowed
            .path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let (all, used): (&[&str], &[&str]) = match ext.as_str() {
            "shp" => (&["dbf", "shx", "prj", "cpg"], &["dbf", "prj"]),
            "asc" | "grd" => (&["prj"], &["prj"]),
            _ => (&[], &[]),
        };
        let mut parts = Vec::new();
        for e in all {
            let path = allowed.path.with_extension(e);
            // A link that leads nowhere is there too, and refused below.
            if std::fs::symlink_metadata(&path).is_err() {
                continue;
            }
            let asked = Path::new(&allowed.shown)
                .with_extension(e)
                .to_string_lossy()
                .replace('\\', "/");
            let bytes = self
                .check(&asked)
                .and_then(|a| self.read(&a))
                .map_err(|r| {
                    refusal(
                        &r.rule,
                        format!(
                            "`{}` is read with `{asked}`, which is refused: {}",
                            allowed.shown, r.message
                        ),
                    )
                })?;
            if used.contains(e) {
                parts.push(((*e).to_owned(), bytes));
            }
        }
        Ok(parts)
    }

    /// The files under the grants that may be listed (excluded ones and anything a link takes
    /// outside a grant are left out), at most `max` of them.
    pub fn list(&self, max: usize) -> Listing {
        let mut entries = Vec::new();
        let mut more = false;
        for g in &self.grants {
            let Some(root) = &g.path else { continue };
            if root.is_file() {
                self.push_entry(root, &mut entries);
                continue;
            }
            let mut stack = vec![(root.clone(), 0usize)];
            while let Some((dir, depth)) = stack.pop() {
                let Ok(rd) = std::fs::read_dir(&dir) else {
                    continue;
                };
                let mut items: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
                items.sort();
                for p in items {
                    if entries.len() >= max {
                        more = true;
                        break;
                    }
                    let Ok(sm) = std::fs::symlink_metadata(&p) else {
                        continue;
                    };
                    if sm.is_dir() && !sm.file_type().is_symlink() {
                        // An excluded folder is left out whole.
                        let excluded = p
                            .strip_prefix(root)
                            .map_or(true, |rel| self.excluded(&p, rel).is_some());
                        if g.subfolders && depth < 16 && !excluded {
                            stack.push((p, depth + 1));
                        }
                        continue;
                    }
                    self.push_entry(&p, &mut entries);
                }
            }
        }
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        entries.dedup_by(|a, b| a.path == b.path);
        Listing {
            grants: self.granted(),
            entries,
            more,
        }
    }

    fn push_entry(&self, p: &Path, entries: &mut Vec<ListEntry>) {
        let (readable, why, allowed) = match self.check_full(p, &display(p)) {
            Ok(a) if a.size > self.max_read => (
                false,
                Some(format!("over the {} byte read limit", self.max_read)),
                a,
            ),
            Ok(a) => {
                let kind = logos_readers::kind_of(&a.shown);
                match kind {
                    Ok(_) => (true, None, a),
                    Err(e) => (false, Some(e.message), a),
                }
            }
            // Excluded, or a link that leaves the grant: not listed at all.
            Err(_) => return,
        };
        let modified_ms = std::fs::metadata(&allowed.path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64);
        entries.push(ListEntry {
            kind: logos_readers::kind_of(&allowed.shown)
                .ok()
                .map(|k| k.as_str().to_owned()),
            path: allowed.shown,
            bytes: allowed.size,
            modified_ms,
            readable,
            why,
        });
    }
}

/// Opens a file for reading without following a link in its last component.
fn open_no_follow(p: &Path) -> std::io::Result<std::fs::File> {
    let mut o = std::fs::OpenOptions::new();
    o.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_FLAG_OPEN_REPARSE_POINT: open a link itself, not what it points to.
        o.custom_flags(0x0020_0000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.custom_flags(libc_o_nofollow());
    }
    o.open(p)
}

/// How many names (hard links) an open file has.
#[cfg(windows)]
fn link_count(file: &std::fs::File) -> std::io::Result<u64> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };
    // SAFETY: the handle is the open file's, and the structure is plain data the call fills.
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) };
    if ok == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(u64::from(info.nNumberOfLinks))
}

/// The canonical path of an open file, in the form `std::fs::canonicalize` gives (it asks the
/// same function).
#[cfg(windows)]
fn opened_path(file: &std::fs::File) -> std::io::Result<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::GetFinalPathNameByHandleW;
    let mut buf = vec![0u16; 512];
    loop {
        // SAFETY: the handle is the open file's, and the buffer holds `buf.len()` characters.
        // Flags 0: FILE_NAME_NORMALIZED and VOLUME_NAME_DOS, as `canonicalize` uses.
        let n = unsafe {
            GetFinalPathNameByHandleW(file.as_raw_handle(), buf.as_mut_ptr(), buf.len() as u32, 0)
        } as usize;
        if n == 0 {
            return Err(std::io::Error::last_os_error());
        }
        if n < buf.len() {
            buf.truncate(n);
            return Ok(PathBuf::from(std::ffi::OsString::from_wide(&buf)));
        }
        buf.resize(n, 0);
    }
}

#[cfg(unix)]
fn link_count(file: &std::fs::File) -> std::io::Result<u64> {
    use std::os::unix::fs::MetadataExt;
    Ok(file.metadata()?.nlink())
}

#[cfg(not(any(windows, unix)))]
fn link_count(_: &std::fs::File) -> std::io::Result<u64> {
    Ok(1)
}

#[cfg(unix)]
fn libc_o_nofollow() -> i32 {
    // O_NOFOLLOW: 0o400000 on Linux, 0x100 on macOS and the BSDs.
    if cfg!(target_os = "linux") {
        0o400000
    } else {
        0x100
    }
}

/// One file under the grants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ListEntry {
    /// Relative to the project with `/`, or absolute.
    pub path: String,
    pub bytes: u64,
    /// `text`, `pdf`, `table`, `spreadsheet`, `document`, `image` or `geo`; none for a kind
    /// Logos doesn't read.
    pub kind: Option<String>,
    /// Milliseconds since 1970-01-01 UTC.
    pub modified_ms: Option<u64>,
    /// Whether `data.read` can read it.
    pub readable: bool,
    /// Why it can't be read, when it can't.
    pub why: Option<String>,
}

/// What `data.list` returns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Listing {
    /// The granted locations, as `logos.toml` gives them.
    pub grants: Vec<String>,
    pub entries: Vec<ListEntry>,
    /// More files than were listed.
    pub more: bool,
}

// ------------------------------------------------------------------------------- capabilities

/// What one `data.read` returns at most: text, and rows of a table or sheet.
pub const READ_TEXT_BYTES: usize = 64 * 1024;
pub const READ_ROWS: usize = 200;
/// The largest file `data.read` opens.
pub const READ_FILE_BYTES: u64 = 25 << 20;
/// Rows `data.describe` summarizes.
pub const DESCRIBE_ROWS: usize = 100_000;
/// The longest value, column name or label one `data.describe` returns, in characters; the whole summary is held to [`READ_TEXT_BYTES`].
pub const DESCRIBE_VALUE_CHARS: usize = 200;
/// The most of a data dictionary one `data.read` returns.
pub const DICTIONARY_BYTES: usize = 16 * 1024;

/// `text` cut to at most `max` bytes at a character boundary, with `…` when it was cut.
fn cut_bytes(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_owned();
    }
    let mut at = max.saturating_sub('…'.len_utf8());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    format!("{}…", &text[..at])
}

/// `text` cut to at most `max` characters, with `…` when it was cut.
fn cut_chars(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

/// A table's summary held to one read's size: each value, name and label cut to
/// [`DESCRIBE_VALUE_CHARS`], and columns past [`READ_TEXT_BYTES`] of JSON left out, with a note.
fn fit_summary(mut t: logos_readers::TableSummary) -> logos_readers::TableSummary {
    for c in &mut t.columns {
        c.name = cut_chars(&c.name, DESCRIBE_VALUE_CHARS);
        c.label = c
            .label
            .as_deref()
            .map(|l| cut_chars(l, DESCRIBE_VALUE_CHARS));
        for (v, _) in &mut c.top {
            *v = cut_chars(v, DESCRIBE_VALUE_CHARS);
        }
    }
    t.name = cut_chars(&t.name, DESCRIBE_VALUE_CHARS);
    for n in &mut t.notes {
        *n = cut_chars(n, DESCRIBE_VALUE_CHARS);
    }
    // The rest of the summary, with room for the result's other fields and the note.
    let columns: Vec<usize> = t.columns.iter().map(|c| json_len(c) + 1).collect();
    let mut used = json_len(&t) - columns.iter().sum::<usize>() + 512;
    let mut kept = 0;
    for n in columns {
        if used + n > READ_TEXT_BYTES {
            break;
        }
        used += n;
        kept += 1;
    }
    let dropped = t.columns.len() - kept;
    if dropped > 0 {
        t.columns.truncate(kept);
        t.notes.push(format!(
            "{dropped} more column{} not summarized here: one summary is held to {}; read the file's rows with data.read",
            if dropped == 1 { "" } else { "s" },
            logos_readers::size_text(READ_TEXT_BYTES as u64)
        ));
    }
    t
}

/// The length of a value as JSON.
fn json_len<T: Serialize>(v: &T) -> usize {
    serde_json::to_string(v).map_or(0, |s| s.len())
}

/// The project a data call is about: the folder of the session's model, else its root.
pub(crate) struct Setup {
    pub(crate) guard: Guard,
    /// The Python a statistical read starts, or why none is started.
    python: Result<String, String>,
    pub(crate) project: Option<logos_project::Project>,
}

impl Setup {
    /// What the readers get for a file: Python only for the statistical files that need it,
    /// and a refusal when the project's interpreter may not be started.
    fn env(
        &self,
        cx: &Context,
        capability: &str,
        name: &str,
    ) -> Result<logos_readers::Env, CallError> {
        let python = if logos_readers::needs_python(name) {
            Some(
                self.python
                    .clone()
                    .map_err(|m| refused(cx, capability, refusal("python", m)))?,
            )
        } else {
            None
        };
        Ok(logos_readers::Env { python })
    }
}

pub(crate) fn setup(cx: &Context, capability: &str) -> Result<Setup, CallError> {
    let dir = cx
        .session
        .model
        .as_deref()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .or_else(|| cx.session.root.clone())
        .ok_or_else(|| {
            CallError::not_found("no model is open in this session; call project.open first")
        })?;
    let project = match cx.host.text(&dir.join(PROJECT_FILE)) {
        Some(t) => Some(Project::parse(&dir, &t).map_err(|e| CallError::failed(e.to_string()))?),
        None => None,
    };
    let (asked, interpreter) = logos_project::confirmed::of_project(project.as_ref())
        .map_err(|e| CallError::failed(e.to_string()))?;
    // only what the user confirmed in the app applies; a
    // change made outside it waits for the user.
    let standing = logos_project::confirmed::standing(
        cx.host.confirmations().as_deref(),
        &dir,
        &asked,
        interpreter.as_deref(),
    );
    let access: DataAccess = standing.access;
    // A project whose data may go only to local providers gives none to an AI session that
    // may send it off this computer. Decided here, for each call and the project it reads:
    // the assistant's turn says whether its provider is local; scripts
    // and agents connected through the local API or MCP get none unless they gave a local
    // agent's key, whatever channel they name (`Permissions::local`).
    if access.local_only && !cx.session.is_local() {
        let message = if matches!(cx.session.channel, Channel::Mcp | Channel::Api) {
            "This project is set to local only: its data goes only to the app's own assistant with a provider on this computer, and to scripts and agents connected with a local agent's key. This client gave none, so data access is refused. The user can make a key in Logos's Settings (Local agents) for a program whose model, if it has one, runs on this computer, or change the setting on the Project page."
        } else {
            "This project is set to local only: the data tools work only with a provider on this computer, and this turn's provider is not one, so data access is refused. The user can choose a local provider, or change the setting on the Project page."
        };
        return Err(refused(cx, capability, refusal("local-only", message)));
    }
    let secret = project
        .as_ref()
        .map(Project::secret_files)
        .unwrap_or_default();
    Ok(Setup {
        guard: Guard::new(&dir, &access, &secret, READ_FILE_BYTES)
            .holding(standing.held.as_ref().map(|h| h.sentence())),
        python: standing.interpreter.program(),
        project,
    })
}

/// Data calls are reads, which the layer doesn't log; these log themselves, with the path and
/// the range, so the user sees what was read.
fn log(cx: &Context, capability: &str, summary: &str, outcome: Outcome) {
    cx.host.record(ActivityEntry::new(
        &cx.session.actor,
        capability,
        summary,
        outcome,
    ));
}

pub(crate) fn refused(cx: &Context, capability: &str, r: Refusal) -> CallError {
    log(cx, capability, &r.message, Outcome::Refused);
    let kind = if r.rule == "missing" {
        ErrorKind::NotFound
    } else {
        ErrorKind::Refused
    };
    CallError::new(kind, r.message)
}

fn read_failed(cx: &Context, capability: &str, e: logos_readers::ReadError) -> CallError {
    log(cx, capability, &e.message, Outcome::Failed);
    CallError::failed(e.message)
}

// ---- data.list

/// How many files to list.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DataListParams {
    /// At most this many files; 500 when left out, never more than 2,000.
    pub max: Option<usize>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DataListResult {
    pub summary: String,
    #[serde(flatten)]
    pub listing: Listing,
}

pub struct DataList;

impl Capability for DataList {
    const NAME: &'static str = "data.list";
    const DESCRIPTION: &'static str = "Lists the files in the data locations the user granted (logos.toml [data.access]), with size, kind, modified time and whether data.read can read each. Excluded files are not listed.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = DataListParams;
    type Output = DataListResult;

    fn call(cx: &Context, p: DataListParams) -> Result<DataListResult, CallError> {
        let s = setup(cx, Self::NAME)?;
        let listing = s.guard.list(p.max.unwrap_or(500).min(2000));
        let summary = if listing.grants.is_empty() {
            "No data locations are granted; the user can grant them from the chat's Data control or the Project page.".to_owned()
        } else {
            format!(
                "Listed {} file{} in {} granted location{}{}.",
                listing.entries.len(),
                if listing.entries.len() == 1 { "" } else { "s" },
                listing.grants.len(),
                if listing.grants.len() == 1 { "" } else { "s" },
                if listing.more {
                    " (more not listed)"
                } else {
                    ""
                }
            )
        };
        let summary = s.guard.with_held(summary);
        log(cx, Self::NAME, &summary, Outcome::Done);
        Ok(DataListResult { summary, listing })
    }
}

// ---- data.read

/// What to read. Fields that don't apply to the file's kind are ignored.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DataReadParams {
    /// Relative to the project folder, or absolute; it must be under a grant.
    pub path: String,
    /// Text and documents: the first byte of the text to return.
    pub offset: Option<u64>,
    /// Text and documents: bytes of text to return (at most 65,536).
    pub length: Option<u64>,
    /// PDF: the first page, counted from 1.
    pub first_page: Option<u32>,
    /// PDF: the last page.
    pub last_page: Option<u32>,
    /// Spreadsheet: the sheet; all sheets when left out.
    pub sheet: Option<String>,
    /// Table or sheet: the first row, counted from 0 after the header.
    pub first_row: Option<usize>,
    /// Table or sheet: how many rows (at most 200).
    pub rows: Option<usize>,
}

/// An image `data.read` returns.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImageResult {
    /// `image/png`, `image/jpeg`, `image/gif` or `image/webp`.
    pub mime_type: String,
    /// Base64.
    pub data: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DataReadResult {
    /// What was read: the path and the range.
    pub summary: String,
    pub path: String,
    /// `text`, `pdf`, `table`, `spreadsheet`, `document`, `image` or `geo`.
    pub kind: String,
    pub detail: String,
    /// The file's size.
    pub bytes: u64,
    /// The text: a document's text, a table's schema and rows, a PDF's pages, a dataset's
    /// description. Empty for an image.
    pub text: String,
    /// What was not returned ("showing 50 of 120,000 rows") and how the file was read.
    pub notes: Vec<String>,
    /// For an image.
    pub image: Option<ImageResult>,
    /// The file's data dictionary, when `logos.toml` names one.
    pub dictionary: Option<String>,
}

/// "rows 1 to 200", "pages 2 to 5", "bytes 0 to 65,536", for the log and the tool card.
fn range_text(p: &DataReadParams, kind: logos_readers::Kind) -> String {
    use logos_readers::Kind;
    match kind {
        Kind::Table | Kind::Spreadsheet => {
            let first = p.first_row.unwrap_or(0);
            let n = p.rows.unwrap_or(READ_ROWS).min(READ_ROWS);
            let sheet = p
                .sheet
                .as_deref()
                .map(|s| format!("sheet \"{s}\", "))
                .unwrap_or_default();
            format!("{sheet}rows {} to {}", first + 1, first + n)
        }
        Kind::Pdf => match (p.first_page, p.last_page) {
            (None, None) => "all pages".into(),
            (f, l) => format!(
                "pages {} to {}",
                f.unwrap_or(1),
                l.map_or("the end".into(), |l| l.to_string())
            ),
        },
        Kind::Text | Kind::Document => {
            let o = p.offset.unwrap_or(0);
            let n = p
                .length
                .unwrap_or(READ_TEXT_BYTES as u64)
                .min(READ_TEXT_BYTES as u64);
            format!("bytes {o} to {}", o + n)
        }
        Kind::Image => "the image".into(),
        Kind::Geo => "a description".into(),
    }
}

/// The data dictionary `logos.toml` names for a file, as text.
fn dictionary_of(s: &Setup, shown: &str) -> Option<String> {
    let entry = s
        .project
        .as_ref()?
        .files()
        .ok()?
        .into_iter()
        .find(|f| f.path == shown)?;
    let d = entry.dictionary?;
    let guard_ok = s.guard.check(&d).ok()?;
    let bytes = s.guard.read(&guard_ok).ok()?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let dict = logos_project::DataDictionary::parse(&text).ok()?;
    let mut out = String::new();
    if let Some(desc) = &dict.description {
        out.push_str(&format!("{desc}\n"));
    }
    for c in &dict.columns {
        out.push_str(&format!("- {}", c.name));
        let extra: Vec<&str> = [&c.r#type, &c.unit, &c.description]
            .into_iter()
            .filter_map(|x| x.as_deref())
            .collect();
        if !extra.is_empty() {
            out.push_str(&format!(": {}", extra.join("; ")));
        }
        out.push('\n');
        if out.len() > DICTIONARY_BYTES {
            break;
        }
    }
    if out.len() > DICTIONARY_BYTES {
        out = cut_bytes(&out, DICTIONARY_BYTES - 64);
        out.push_str(&format!(
            "\n(the dictionary is longer; {} of it is shown)",
            logos_readers::size_text(DICTIONARY_BYTES as u64)
        ));
    }
    Some(out)
}

pub struct DataRead;

impl Capability for DataRead {
    const NAME: &'static str = "data.read";
    const DESCRIPTION: &'static str = "Reads a file under the data locations the user granted: text and documents by offset and length, a PDF by pages, a spreadsheet by sheet and rows, a table as its schema, rows and row count, an image as an image, a geospatial file as a description. Each result says what it did not return. Paths outside the grants are refused.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = DataReadParams;
    type Output = DataReadResult;

    fn summary(p: &DataReadParams) -> String {
        format!("Read {}", p.path)
    }

    fn call(cx: &Context, p: DataReadParams) -> Result<DataReadResult, CallError> {
        use logos_readers::{Kind, Limits, Range};
        let s = setup(cx, Self::NAME)?;
        let allowed = s
            .guard
            .check(&p.path)
            .map_err(|r| refused(cx, Self::NAME, r))?;
        let kind =
            logos_readers::kind_of(&allowed.shown).map_err(|e| read_failed(cx, Self::NAME, e))?;
        let limits = Limits {
            text_bytes: READ_TEXT_BYTES,
            rows: READ_ROWS,
            file_bytes: READ_FILE_BYTES,
            ..Limits::default()
        };
        let range = Range {
            offset: p.offset,
            length: p.length,
            first_page: p.first_page,
            last_page: p.last_page,
            sheet: p.sheet.clone(),
            first_row: p.first_row,
            rows: p.rows,
        };
        let name = allowed
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        // Every read runs in the reader helper, so a file that crashes or hangs
        // its parser ends only the helper.
        let env = s.env(cx, Self::NAME, &name)?;
        let content = if matches!(kind, Kind::Geo) {
            // A shapefile or grid is read with the files beside it, each checked and read
            // through the guard like the dataset, so the reader gets only bytes.
            let parts = s
                .guard
                .sidecars(&allowed)
                .map_err(|r| refused(cx, Self::NAME, r))?;
            let bytes = s
                .guard
                .read(&allowed)
                .map_err(|r| refused(cx, Self::NAME, r))?;
            logos_readers::helper::read_dataset(&name, bytes, parts, &limits)
                .map_err(|e| read_failed(cx, Self::NAME, e))?
        } else {
            // Statistical files too: Python reads a private copy of these bytes, never the
            // path.
            let bytes = s
                .guard
                .read(&allowed)
                .map_err(|r| refused(cx, Self::NAME, r))?;
            logos_readers::helper::read(&name, bytes, &range, &limits, &env)
                .map_err(|e| read_failed(cx, Self::NAME, e))?
        };
        let summary = format!(
            "Read {} ({}), {}",
            allowed.shown,
            content.detail,
            range_text(&p, kind)
        );
        log(cx, Self::NAME, &summary, Outcome::Done);
        let image = content.image.as_ref().map(|i| {
            use base64::Engine as _;
            ImageResult {
                mime_type: i.mime.into(),
                data: base64::engine::general_purpose::STANDARD.encode(&i.data),
                width: i.width,
                height: i.height,
            }
        });
        Ok(DataReadResult {
            summary,
            dictionary: dictionary_of(&s, &allowed.shown),
            path: allowed.shown,
            kind: kind.as_str().into(),
            detail: content.detail,
            bytes: allowed.size,
            text: content.text,
            notes: content.notes,
            image,
        })
    }
}

// ---- data.describe

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DataDescribeParams {
    /// A table or spreadsheet under a grant.
    pub path: String,
    /// For a spreadsheet: the sheet; the first when left out.
    pub sheet: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DataDescribeResult {
    pub summary: String,
    #[serde(flatten)]
    pub table: logos_readers::TableSummary,
}

pub struct DataDescribe;

impl Capability for DataDescribe {
    const NAME: &'static str = "data.describe";
    const DESCRIPTION: &'static str = "Summarizes a table or spreadsheet under the granted data locations: each column's type, missing values, distinct values, and minimum, maximum, mean and standard deviation or most common values, from at most 100,000 rows.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = DataDescribeParams;
    type Output = DataDescribeResult;

    fn summary(p: &DataDescribeParams) -> String {
        format!("Summarize {}", p.path)
    }

    fn call(cx: &Context, p: DataDescribeParams) -> Result<DataDescribeResult, CallError> {
        use logos_readers::Limits;
        let s = setup(cx, Self::NAME)?;
        let allowed = s
            .guard
            .check(&p.path)
            .map_err(|r| refused(cx, Self::NAME, r))?;
        if allowed.size > READ_FILE_BYTES {
            return Err(refused(
                cx,
                Self::NAME,
                refusal(
                    "size",
                    format!(
                        "`{}` is {} bytes, over the {READ_FILE_BYTES} byte limit for a read.",
                        allowed.shown, allowed.size
                    ),
                ),
            ));
        }
        let limits = Limits {
            describe_rows: DESCRIBE_ROWS,
            file_bytes: READ_FILE_BYTES,
            ..Limits::default()
        };
        let name = allowed
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let env = s.env(cx, Self::NAME, &name)?;
        // Read through the guard, not by path, and summarized in the reader
        // helper.
        let bytes = s
            .guard
            .read(&allowed)
            .map_err(|r| refused(cx, Self::NAME, r))?;
        let table =
            logos_readers::helper::describe(&name, bytes, p.sheet.as_deref(), &limits, &env)
                .map_err(|e| read_failed(cx, Self::NAME, e))?;
        let table = fit_summary(table);
        let summary = format!(
            "Summarized {} ({} columns, {} rows read{})",
            allowed.shown,
            table.columns.len(),
            table.rows_read,
            table
                .total_rows
                .filter(|t| *t > table.rows_read)
                .map(|t| format!(" of {t}"))
                .unwrap_or_default()
        );
        log(cx, Self::NAME, &summary, Outcome::Done);
        Ok(DataDescribeResult { summary, table })
    }
}

/// The data capabilities, for the table.
pub(crate) fn entries() -> Vec<crate::Entry> {
    vec![
        crate::entry::<DataList>(),
        crate::entry::<DataRead>(),
        crate::entry::<DataDescribe>(),
    ]
}

#[cfg(test)]
#[path = "data_guard_tests.rs"]
mod guard_tests;

#[cfg(test)]
#[path = "data_cap_tests.rs"]
mod cap_tests;
