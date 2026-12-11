//! `logos data check DIR [--cluster] [--exportable]`: what is the class of every dataset in a
//! folder, and may it be shared.
//!
//! It reads only the `*.dictionary.toml` files, never the data files, and prints names and
//! words from the dictionaries, never values.

use std::path::{Path, PathBuf};

use logos_project::{Class, Cluster, DataDictionary, Permission};

pub const USAGE: &str = "\
  logos data check DIR [--cluster] [--exportable]

  data check     report, for every *.dictionary.toml under DIR, the class, whether it is
                 Indigenous data, the permission on record, whether it is withdrawn and what
                 it was derived from, and apply the rules for sharing; exit code 0 only when
                 nothing is an error. Data values are never printed.
    --exportable   DIR is going into a model, a package or the public tree: raw files of
                   class site-location or personal, restricted, withdrawn and unreviewed
                   datasets, and community-controlled ones without recorded permission,
                   authority and care statement, are errors (otherwise warnings or notes);
                   a withdrawn dataset is an error either way
    --cluster      also list which datasets may be copied to a cluster and which stay local
";

/// How bad a finding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Note,
    Warning,
    Error,
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub cluster: bool,
    pub exportable: bool,
}

/// One dataset's line in the cluster list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterVerdict {
    pub dataset: String,
    pub may_go: bool,
    pub reason: String,
}

#[derive(Debug, Default)]
pub struct Report {
    /// Printable lines, in order.
    pub lines: Vec<String>,
    pub errors: usize,
    pub warnings: usize,
    pub datasets: usize,
    pub cluster: Vec<ClusterVerdict>,
}

impl Report {
    fn finding(&mut self, level: Level, dataset: &str, text: &str) {
        let tag = match level {
            Level::Note => "note",
            Level::Warning => {
                self.warnings += 1;
                "warning"
            }
            Level::Error => {
                self.errors += 1;
                "ERROR"
            }
        };
        self.lines.push(format!("  {tag}: {dataset}: {text}"));
    }
}

pub fn run(args: &[&str]) -> Result<(), String> {
    let mut options = Options::default();
    let mut dir: Option<&str> = None;
    for a in args {
        match *a {
            "--cluster" => options.cluster = true,
            "--exportable" => options.exportable = true,
            "-h" | "--help" | "help" => {
                print!("{USAGE}");
                return Ok(());
            }
            flag if flag.starts_with("--") => {
                return Err(format!("unknown option {flag}\n\n{USAGE}"));
            }
            d if dir.is_none() => dir = Some(d),
            _ => return Err(format!("only one folder\n\n{USAGE}")),
        }
    }
    let dir = dir.ok_or_else(|| format!("which folder?\n\n{USAGE}"))?;
    let report = check_dir(Path::new(dir), &options)?;
    for line in &report.lines {
        println!("{line}");
    }
    println!(
        "{} dataset(s), {} error(s), {} warning(s)",
        report.datasets, report.errors, report.warnings
    );
    if options.cluster {
        println!("cluster:");
        for v in &report.cluster {
            let word = if v.may_go { "may go" } else { "stays local" };
            println!("  {word}: {}: {}", v.dataset, v.reason);
        }
    }
    if report.errors > 0 {
        Err(format!(
            "{} error(s) in the data dictionaries",
            report.errors
        ))
    } else {
        Ok(())
    }
}

/// Folders never searched.
const SKIP: [&str; 4] = ["target", ".git", "node_modules", ".venv"];
/// A folder with this name is local only: never exported, never copied (see `companions.rs`).
const PRIVATE: &str = "private";

fn find_dictionaries(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| format!("cannot read {}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    entries.sort();
    for p in entries {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if p.is_dir() {
            if !SKIP.contains(&name) {
                find_dictionaries(&p, out)?;
            }
        } else if name.ends_with(".dictionary.toml") {
            out.push(p);
        }
    }
    Ok(())
}

fn in_private(rel: &Path) -> bool {
    rel.components()
        .any(|c| c.as_os_str().to_str() == Some(PRIVATE))
}

fn show<T>(v: Option<T>, f: impl Fn(T) -> &'static str, none: &'static str) -> &'static str {
    v.map(f).unwrap_or(none)
}

/// Checks every dictionary under `dir`.
pub fn check_dir(dir: &Path, options: &Options) -> Result<Report, String> {
    if !dir.is_dir() {
        return Err(format!("{} is not a folder", dir.display()));
    }
    let mut files = Vec::new();
    find_dictionaries(dir, &mut files)?;
    let mut report = Report::default();
    for path in files {
        let rel = path.strip_prefix(dir).unwrap_or(&path);
        let name = rel.to_string_lossy().replace('\\', "/");
        report.datasets += 1;
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                report
                    .lines
                    .push(format!("{name}: cannot be read ({})", e.kind()));
                report.finding(Level::Error, &name, "the dictionary cannot be read");
                continue;
            }
        };
        let d = match DataDictionary::parse(&text) {
            Ok(d) => d,
            Err(e) => {
                report.lines.push(format!("{name}: not understood"));
                report.finding(
                    Level::Error,
                    &name,
                    &format!("the dictionary is not valid: {e}"),
                );
                continue;
            }
        };
        check_one(&mut report, &name, in_private(rel), &d, options);
    }
    Ok(report)
}

fn check_one(
    report: &mut Report,
    name: &str,
    private: bool,
    d: &DataDictionary,
    options: &Options,
) {
    let s = d.sensitivity.clone().unwrap_or_default();
    let classes = d.classes_present();
    let class = d.effective_class();
    let indigenous = match s.indigenous {
        Some(true) => "yes",
        Some(false) => "no",
        None => "not said",
    };
    let permission = show(s.permission, Permission::as_str, Permission::None.as_str());
    let stricter = if class != d.file_class() {
        " (a column is stricter than the file)"
    } else {
        ""
    };
    let present = if classes.len() > 1 {
        let words: Vec<&str> = classes.iter().map(|c| c.as_str()).collect();
        format!(", classes present: {}", words.join(", "))
    } else {
        String::new()
    };
    let derived = d
        .derived_from
        .as_deref()
        .map(|f| format!(", derived from {f}"))
        .unwrap_or_default();
    report.lines.push(format!(
        "{name}: class {}{stricter}{present}, indigenous {indigenous}, permission {permission}, withdrawn {}{derived}{}",
        class.as_str(),
        if s.withdrawn { "yes" } else { "no" },
        if private { ", in a private folder" } else { "" },
    ));

    // Withdrawn: an error whatever the folder, and the cluster never gets it.
    if s.withdrawn {
        let on = s
            .withdrawn_on
            .as_deref()
            .map(|d| format!(" on {d}"))
            .unwrap_or_default();
        report.finding(
            Level::Error,
            name,
            &format!("the authority withdrew this dataset{on}; do not use, export or share it"),
        );
    }

    // A legacy upload answer with no class: say exactly what to set.
    if d.has_unclassified_site_answer() {
        report.finding(
            Level::Warning,
            name,
            "the upload answer says this may involve sites or a community-governed dataset, and no \
             class has been set since, so it is treated as restricted; review it, then set [sensitivity] class \
             (and indigenous, permission, authority) to what applies",
        );
    }

    let strict = if options.exportable {
        Level::Error
    } else {
        Level::Warning
    };
    // A private folder is never exported or copied: the sharing rules have nothing to refuse.
    // Every rule is tested against every class present, not against the strictest one.
    if !private {
        for class in &classes {
            match class {
                Class::Unreviewed => report.finding(
                    strict,
                    name,
                    "nobody has classified this dataset (no [sensitivity] class)",
                ),
                Class::Restricted => report.finding(
                    if options.exportable {
                        Level::Error
                    } else {
                        Level::Note
                    },
                    name,
                    "restricted: no tool exports, packages, records or copies it",
                ),
                Class::SiteLocation | Class::Personal if options.exportable => report.finding(
                    Level::Error,
                    name,
                    &format!(
                        "raw {} values must not be in an exportable folder; use a derived file \
                         (coarsened, dropped, pseudonymized or aggregated) and keep the raw file \
                         in data/private",
                        class.as_str()
                    ),
                ),
                Class::CommunityControlled => {
                    let mut missing = Vec::new();
                    if s.permission != Some(Permission::Recorded) {
                        missing.push("permission = \"recorded\"");
                    }
                    if s.authority.as_deref().is_none_or(|a| a.trim().is_empty()) {
                        missing.push("authority");
                    }
                    if s.care_statement
                        .as_deref()
                        .is_none_or(|a| a.trim().is_empty())
                    {
                        missing.push("care_statement");
                    }
                    if !missing.is_empty() {
                        report.finding(
                            strict,
                            name,
                            &format!("community-controlled data needs {}", missing.join(", ")),
                        );
                    }
                }
                _ => {}
            }
        }
        if s.indigenous == Some(true) && s.permission != Some(Permission::Recorded) {
            report.finding(
                Level::Warning,
                name,
                "Indigenous data without recorded permission; consult the authority, then record it",
            );
        }
    } else if options.exportable {
        report.finding(
            Level::Note,
            name,
            "in a private folder: left out of exports and packages",
        );
    }

    if options.cluster {
        report.cluster.push(cluster_verdict(name, private, d));
    }
}

/// May this dataset be copied to a cluster?
fn cluster_verdict(name: &str, private: bool, d: &DataDictionary) -> ClusterVerdict {
    let s = d.sensitivity.clone().unwrap_or_default();
    let classes = d.classes_present();
    let has = |c: Class| classes.contains(&c);
    let local = |why: &str| ClusterVerdict {
        dataset: name.to_owned(),
        may_go: false,
        reason: why.to_owned(),
    };
    let go = |why: &str| ClusterVerdict {
        dataset: name.to_owned(),
        may_go: true,
        reason: why.to_owned(),
    };
    if private {
        return local("in a private folder");
    }
    if s.withdrawn {
        return local("withdrawn");
    }
    if has(Class::Restricted) {
        return local("restricted: never to a cluster");
    }
    let all_public = classes.iter().all(|c| *c == Class::Public);
    let present = classes
        .iter()
        .map(|c| c.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    match s.cluster {
        Some(Cluster::No) => local("cluster = no"),
        Some(Cluster::TransformedOnly) => {
            if d.derived_from.is_some() && all_public {
                go("cluster = transformed-only, and this is a derived file")
            } else {
                local("cluster = transformed-only: only its derived files may go")
            }
        }
        Some(Cluster::Yes) => {
            // Each rule against every class present.
            if let Some(raw) = classes.iter().find(|c| c.raw_stays_local()) {
                local(&format!(
                    "class {}: raw values never leave the machine, so cluster = yes does not apply",
                    raw.as_str()
                ))
            } else if has(Class::CommunityControlled) && s.permission != Some(Permission::Recorded)
            {
                local("community-controlled without recorded permission")
            } else {
                go("cluster = yes")
            }
        }
        None => {
            if all_public {
                go("class public")
            } else {
                local(&format!(
                    "classes present: {present}; no cluster rule says it may go"
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests;
