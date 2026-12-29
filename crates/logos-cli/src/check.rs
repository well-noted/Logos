//! `logos check`.

use std::path::{Path, PathBuf};
use std::process::Command;

use logos_bridge_client::{Bridge, BridgeConfig, find_netlogo_home};
use logos_project::check::{Environment, Finding, Severity, check};
use logos_project::{PROJECT_FILE, Project};

/// Checks against this machine.
struct Machine {
    store: Option<Box<dyn logos_secrets::SecretStore>>,
    project_id: Option<String>,
}

impl Environment for Machine {
    fn run_python(&self, interpreter: &str, args: &[&str]) -> Option<String> {
        // Arguments as a list, never joined into one string.
        let out = Command::new(interpreter).args(args).output().ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn has_secret(&self, name: &str) -> bool {
        match &self.store {
            Some(store) => logos_secrets::resolve(
                store.as_ref(),
                self.project_id.as_deref(),
                &[name.to_owned()],
            )
            .is_ok_and(|r| r.contains_key(name)),
            None => std::env::var_os(name).is_some_and(|v| !v.is_empty()),
        }
    }

    fn netlogo_home(&self, version: &str) -> Option<PathBuf> {
        find_netlogo_home(version)
    }
}

/// The bridge jar (`logos_bridge_client::find_bridge_jar`).
pub use logos_bridge_client::find_bridge_jar as bridge_jar;

fn line_of(code: &str, offset: u64) -> usize {
    // NetLogo reports offsets in UTF-16 code units; outside the Basic Multilingual Plane this
    // is approximate.
    let mut units = 0u64;
    let mut line = 1;
    for c in code.chars() {
        if units >= offset {
            break;
        }
        if c == '\n' {
            line += 1;
        }
        units += c.len_utf16() as u64;
    }
    line
}

/// Opens the model in NetLogo through the bridge and reports whether it compiles.
fn compile(project: &Project, version: &str) -> Vec<Finding> {
    let finding = |severity, message: String| Finding {
        severity,
        subject: "compile".into(),
        message,
    };
    let Some(home) = find_netlogo_home(version) else {
        return vec![finding(
            Severity::Error,
            format!("NetLogo {version} not found"),
        )];
    };
    let Some(jar) = bridge_jar() else {
        return vec![finding(
            Severity::Error,
            "bridge jar not found; build it (cd bridge; .\\gradlew.bat jar) or set LOGOS_BRIDGE_JAR".into(),
        )];
    };
    let model = match project.model_path() {
        Ok(m) => m,
        Err(e) => return vec![finding(Severity::Error, e.to_string())],
    };
    let bridge = match Bridge::spawn(&BridgeConfig::new(home, version, jar)) {
        Ok(b) => b,
        Err(e) => {
            return vec![finding(
                Severity::Error,
                format!("bridge failed to start: {e}"),
            )];
        }
    };
    let mut out = Vec::new();
    match bridge.open(&model) {
        Err(e) => out.push(finding(
            Severity::Error,
            format!("NetLogo can't open the model: {e}"),
        )),
        Ok(r) if r.compiled => {
            out.push(finding(
                Severity::Ok,
                format!("compiles in NetLogo {version}"),
            ));
            out.extend(widget_code_findings(&bridge, r.workspace, &model));
        }
        Ok(r) => {
            let code = std::fs::read_to_string(&model)
                .ok()
                .and_then(|t| logos_nlogox::Nlogox::parse(t).ok())
                .and_then(|f| f.code().ok())
                .unwrap_or_default();
            let errors: Vec<String> = r
                .errors
                .iter()
                .map(|e| match &e.span.file {
                    Some(f) if !f.is_empty() => format!("{} ({f})", e.message),
                    _ => format!("line {}: {}", line_of(&code, e.span.start), e.message),
                })
                .collect();
            out.push(finding(Severity::Error, errors.join("; ")));
        }
    }
    let _ = bridge.shutdown();
    out
}

/// The code in the model's widgets (monitor reporters, button, plot and pen commands, slider
/// limits written as reporters), compiled with the model's code: one finding per piece that
/// does not compile, naming the widget.
fn widget_code_findings(
    bridge: &Bridge,
    workspace: logos_bridge_client::protocol::WorkspaceId,
    model: &Path,
) -> Vec<Finding> {
    let Some(file) = std::fs::read_to_string(model)
        .ok()
        .and_then(|t| logos_nlogox::Nlogox::parse(t).ok())
    else {
        return Vec::new();
    };
    let code = file.code().unwrap_or_default();
    let problems = logos_nlogox::validate::check_widget_code(&file, &code, |source| {
        match bridge.check(workspace, source) {
            Ok(r) => r.errors.first().map(|e| e.message.clone()),
            Err(e) => Some(e.to_string()),
        }
    });
    if problems.is_empty() {
        return vec![Finding {
            severity: Severity::Ok,
            subject: "widget code".into(),
            message: "the monitors, buttons and plots' code compiles".into(),
        }];
    }
    problems
        .into_iter()
        .map(|p| Finding {
            severity: Severity::Error,
            subject: "widget code".into(),
            message: p.text(),
        })
        .collect()
}

/// The project `logos project init --yes` would write, kept in memory.
pub fn detected_project(dir: &Path) -> Result<Project, String> {
    detected_project_of(dir, None)
}

/// The same, for a named model file in the directory when one was given.
fn detected_project_of(dir: &Path, model: Option<String>) -> Result<Project, String> {
    let model = crate::init::find_model(dir, model)?;
    logos_project::detect::detected_project(dir, &model)
}

/// What `logos check` was pointed at: a project directory, or a model file in one.
#[derive(Debug, PartialEq, Eq)]
struct Target {
    dir: PathBuf,
    model: Option<String>,
}

/// A directory is checked as it is; a `.nlogox` file is checked as the model of the directory
/// it is in. A `.nlogo` file has to be converted first (`logos convert`).
fn target_of(path: &Path) -> Result<Target, String> {
    if !path.is_file() {
        return Ok(Target {
            dir: path.to_owned(),
            model: None,
        });
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".nlogo") {
        return Err(format!(
            "{name} is a .nlogo file; convert it first (logos convert {name}) and check the .nlogox"
        ));
    }
    if !lower.ends_with(".nlogox") {
        return Err(format!(
            "{} is neither a project directory nor a .nlogox model",
            path.display()
        ));
    }
    let dir = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_owned(),
        _ => PathBuf::from("."),
    };
    Ok(Target {
        dir,
        model: Some(name),
    })
}

pub fn run(args: &[&str]) -> Result<(), String> {
    let mut dir = PathBuf::from(".");
    let mut compile_too = false;
    let mut derive = true;
    for a in args {
        match *a {
            "--compile" => compile_too = true,
            "--no-derive" => derive = false,
            s if s.starts_with("--") => return Err(format!("unknown option {s}")),
            s => dir = PathBuf::from(s),
        }
    }
    let Target { dir, model } = target_of(&dir)?;
    let project = if dir.join(PROJECT_FILE).exists() {
        Project::open(&dir).map_err(|e| e.to_string())?
    } else {
        let p = detected_project_of(&dir, model)?;
        println!(
            "No {PROJECT_FILE} in {}; checking the files the model's code refers to. \
             Run `logos project init` to review and save the list.",
            dir.display()
        );
        p
    };
    let declares_secrets = project
        .secrets()
        .is_ok_and(|s| !s.required.is_empty() || !s.optional.is_empty());
    let store = if declares_secrets {
        match crate::secrets::store() {
            Ok(s) => Some(s),
            Err(e) => {
                println!("Secrets store not available ({e}); checking the environment only.");
                None
            }
        }
    } else {
        None
    };
    let machine = Machine {
        store,
        project_id: project.id(),
    };
    if derive {
        make_derived(&project);
    }
    let mut findings = check(&project, &machine);
    suggest_native(&mut findings);
    if compile_too {
        let version = project
            .engine()
            .and_then(|e| e.strip_prefix("netlogo-").map(str::to_owned))
            .unwrap_or_else(|| "7.0.4".into());
        findings.extend(compile(&project, &version));
    }
    print_findings(&dir, &findings);
    println!("{}", engine_label_line(&project));
    let errors = findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .count();
    let warnings = findings
        .iter()
        .filter(|f| f.severity == Severity::Warning)
        .count();
    println!("\n{errors} problem(s), {warnings} warning(s)");
    if errors > 0 {
        Err("the project is not ready to run".into())
    } else {
        Ok(())
    }
}

/// Where the project needs NetLogo and there is none, says how to use the native engine.
fn suggest_native(findings: &mut [Finding]) {
    for f in findings {
        if f.subject == "engine" && f.message.ends_with("set LOGOS_NETLOGO_HOME") {
            f.message.push_str(
                ". Or use the native engine, which needs neither NetLogo nor Java: set \
                 kind = \"native\" under [engine] in logos.toml, or add --engine native to \
                 logos run.",
            );
        }
    }
}

/// Makes the derived data files that are out of date (docs/derived-data.md), saying which and
/// why; the check that follows reports every recipe.
fn make_derived(project: &Project) {
    let Ok(refreshed) = logos_project::derived::refresh(project) else {
        return;
    };
    for r in refreshed {
        match r.made {
            None => {}
            Some(Ok(m)) => println!(
                "Made {} ({}): {} rows from {} rows of {}",
                m.output,
                r.before.reason(),
                m.rows,
                m.source_rows,
                r.recipe.source
            ),
            Some(Err(e)) => println!("Could not make {}: {e}", r.recipe.output),
        }
    }
}

/// The model's engine label with its reason; a model that can't be read has no label,
/// which is not a problem of the project's (the findings say what is wrong).
pub fn engine_label_line(project: &Project) -> String {
    let label = project
        .model_path()
        .map_err(|e| e.to_string())
        .and_then(|m| logos_native_bridge::label::label_for_file(&m));
    match label {
        Ok(l) => format!("Engine label: {}: {}", l.label.name(), l.reason),
        Err(e) => {
            let code = project
                .model_path()
                .ok()
                .and_then(|m| std::fs::read_to_string(m).ok())
                .and_then(|t| logos_nlogox::Nlogox::parse(t).ok())
                .and_then(|f| f.code().ok())
                .unwrap_or_default();
            format!("Engine label: none ({})", lines_for_offsets(&e, &code))
        }
    }
}

/// A compile message that ends `(at 2749..2761)`, a byte range of the code, says the line
/// instead: `(line 82)`. Anything else is left as it is.
fn lines_for_offsets(message: &str, code: &str) -> String {
    let Some(at) = message.rfind(" (at ") else {
        return message.to_owned();
    };
    let tail = &message[at + 5..];
    let Some(close) = tail.find(')') else {
        return message.to_owned();
    };
    let Some(start) = tail[..close]
        .split_once("..")
        .and_then(|(a, _)| a.parse::<usize>().ok())
    else {
        return message.to_owned();
    };
    let upto = start.min(code.len());
    let line = 1 + code.as_bytes()[..upto]
        .iter()
        .filter(|b| **b == b'\n')
        .count();
    format!("{} (line {line}){}", &message[..at], &tail[close + 1..])
}

fn print_findings(dir: &Path, findings: &[Finding]) {
    println!("Checking {}", dir.display());
    for f in findings {
        let mark = match f.severity {
            Severity::Ok => "ok     ",
            Severity::Warning => "warning",
            Severity::Error => "PROBLEM",
        };
        println!("  {mark}  {}: {}", f.subject, f.message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("logos-check-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn offsets_in_a_message_become_a_line() {
        let code = "to setup
  crt 1
  bogus-name
end
";
        let at = code.find("bogus-name").unwrap();
        let message = format!(
            "Nothing named BOGUS-NAME has been defined. (at {at}..{})",
            at + 10
        );
        assert_eq!(
            lines_for_offsets(&message, code),
            "Nothing named BOGUS-NAME has been defined. (line 3)"
        );
        assert_eq!(
            lines_for_offsets("no offsets here", code),
            "no offsets here"
        );
    }

    #[test]
    fn a_directory_is_checked_as_it_is() {
        let dir = scratch("dir");
        assert_eq!(
            target_of(&dir).unwrap(),
            Target {
                dir: dir.clone(),
                model: None
            }
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_nlogox_path_is_its_directory_and_that_model() {
        let dir = scratch("file");
        let model = dir.join("M.NLOGOX");
        std::fs::write(&model, "x").unwrap();
        assert_eq!(
            target_of(&model).unwrap(),
            Target {
                dir: dir.clone(),
                model: Some("M.NLOGOX".into())
            }
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_nlogo_path_says_to_convert_it_and_other_files_are_refused() {
        let dir = scratch("legacy");
        let old = dir.join("M.nlogo");
        std::fs::write(&old, "x").unwrap();
        let e = target_of(&old).unwrap_err();
        assert!(e.contains("logos convert"), "{e}");
        let other = dir.join("notes.txt");
        std::fs::write(&other, "x").unwrap();
        assert!(target_of(&other).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
