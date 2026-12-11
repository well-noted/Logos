//! Capabilities that read the project and the model and change nothing.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use logos_lsp::analysis::Key;
use logos_lsp::program::{FileKey, Program};
use logos_nlogox::{Nlogox, Node, ValueSet, Widget};
use logos_project::check::Severity;
use logos_project::{PROJECT_FILE, Project};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::export::{Exported, export_nlogox};
use crate::outline::{OutlineEntry, outline};
use crate::settings::ProviderKind;
use crate::{CallError, Capability, Category, Context, ErrorKind, Info};

const READ: &[Category] = &[Category::Read];

/// No parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoParams {}

/// The model to read.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
}

fn path_string(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn read_text(cx: &Context, path: &Path) -> Result<String, CallError> {
    cx.host
        .text(path)
        .ok_or_else(|| CallError::not_found(format!("cannot read {}", path_string(path))))
}

fn parse_model(cx: &Context, path: &Path) -> Result<Nlogox, CallError> {
    let text = read_text(cx, path)?;
    Nlogox::parse(text).map_err(|e| {
        CallError::failed(format!(
            "{} is not a model file NetLogo 7 can read: {e}",
            path_string(path)
        ))
    })
}

fn code_of(cx: &Context, path: &Path) -> Result<String, CallError> {
    parse_model(cx, path)?
        .code()
        .map_err(|e| CallError::failed(e.to_string()))
}

/// The project around a model, if its folder has a `logos.toml` Logos can read.
fn project_of(cx: &Context, model: &Path) -> Result<Option<Project>, CallError> {
    let Some(dir) = model.parent() else {
        return Ok(None);
    };
    let Some(text) = cx.host.text(&dir.join(PROJECT_FILE)) else {
        return Ok(None);
    };
    Project::parse(dir, &text)
        .map(Some)
        .map_err(|e| CallError::failed(e.to_string()))
}

/// Line and column (both from 1, the column in characters) of a byte offset.
fn line_col(text: &str, offset: usize) -> (usize, usize) {
    let before = &text[..offset.min(text.len())];
    let line = before.matches('\n').count() + 1;
    let col = before[before.rfind('\n').map_or(0, |i| i + 1)..]
        .chars()
        .count()
        + 1;
    (line, col)
}

// ------------------------------------------------------------------------------- the table

pub struct CapabilitiesList;

impl Capability for CapabilitiesList {
    const NAME: &'static str = "capabilities.list";
    const DESCRIPTION: &'static str = "Lists every capability with its categories and the JSON Schemas of its parameters and result.";
    const CATEGORIES: &'static [Category] = READ;
    type Params = NoParams;
    type Output = Vec<Info>;

    fn call(cx: &Context, _: NoParams) -> Result<Vec<Info>, CallError> {
        Ok(cx.layer.table())
    }
}

// ------------------------------------------------------------------------------- project

/// What to open.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpenParams {
    /// A `.nlogox` file, or a folder with a `logos.toml` or exactly one `.nlogox`.
    pub path: String,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    /// The model's full path.
    pub model: String,
    /// Whether the folder is a Logos project (has a `logos.toml`).
    pub project: bool,
}

pub struct ProjectOpen;

impl Capability for ProjectOpen {
    const NAME: &'static str = "project.open";
    const DESCRIPTION: &'static str = "Chooses the model this session works on: a .nlogox file, or a folder with a logos.toml or a single .nlogox.";
    const CATEGORIES: &'static [Category] = READ;
    type Params = OpenParams;
    type Output = Opened;

    fn call(cx: &Context, p: OpenParams) -> Result<Opened, CallError> {
        let path = cx.resolve(&p.path)?;
        let model = if path.is_dir() {
            model_in_folder(cx, &path)?
        } else {
            path
        };
        // Reading it checks that it is a model file.
        parse_model(cx, &model)?;
        // The assistant stays in the chat's project: a folder below it
        // with a logos.toml of its own is another project, with its own grants and privacy
        // setting, which the turn was not started for. (A `logos serve` or `logos mcp` folder
        // may hold several projects on purpose; their data calls are judged per project.)
        if cx.session.actor == crate::Actor::Assistant
            && let Some(root) = &cx.session.root
            && let Some(dir) = model.parent()
        {
            let resolved = |p: &Path| logos_project::confirmed::resolve(p);
            if resolved(dir) != resolved(root) && cx.host.text(&dir.join(PROJECT_FILE)).is_some() {
                return Err(CallError::new(
                    ErrorKind::Refused,
                    format!(
                        "{} is in another Logos project (its folder has a logos.toml of its own), and this session may work only in the project it was opened for. The user can open that model in Logos and ask there.",
                        path_string(&model)
                    ),
                ));
            }
        }
        let project = project_of(cx, &model)?.is_some();
        cx.set_model(model.clone());
        Ok(Opened {
            model: path_string(&model),
            project,
        })
    }
}

fn model_in_folder(cx: &Context, dir: &Path) -> Result<PathBuf, CallError> {
    if let Some(text) = cx.host.text(&dir.join(PROJECT_FILE)) {
        let project = Project::parse(dir, &text).map_err(|e| CallError::failed(e.to_string()))?;
        return project
            .model_path()
            .map_err(|e| CallError::failed(e.to_string()));
    }
    let models: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| CallError::not_found(format!("cannot read {}: {e}", path_string(dir))))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "nlogox"))
        .collect();
    match models.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(CallError::not_found(format!(
            "{} has no logos.toml and no .nlogox file",
            path_string(dir)
        ))),
        _ => Err(CallError::new(
            ErrorKind::InvalidParams,
            format!(
                "{} has no logos.toml and more than one .nlogox file; give the model's path",
                path_string(dir)
            ),
        )),
    }
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    /// The project folder.
    pub dir: String,
    /// The model file, relative to the folder.
    pub model: String,
    /// Whether the folder has a `logos.toml`; without one the other fields are empty.
    pub project: bool,
    /// The engine the project was last run on, for example `netlogo-7.0.4`.
    pub engine: Option<String>,
    pub files: Vec<FileSummary>,
    pub python: Option<PythonSummary>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FileSummary {
    /// Relative to the project folder, with `/` separators.
    pub path: String,
    /// `input`, `output`, `code` or `config`.
    pub role: String,
    pub description: Option<String>,
    pub dictionary: Option<String>,
    pub language: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PythonSummary {
    pub requirements: Option<String>,
    pub interpreter: Option<String>,
}

pub struct ProjectInfo;

impl Capability for ProjectInfo {
    const NAME: &'static str = "project.info";
    const DESCRIPTION: &'static str = "Describes the model's project from logos.toml: engine, files with their roles, Python settings.";
    const CATEGORIES: &'static [Category] = READ;
    type Params = ModelParams;
    type Output = ProjectSummary;

    fn call(cx: &Context, p: ModelParams) -> Result<ProjectSummary, CallError> {
        let model = cx.model(p.model.as_deref())?;
        let dir = model.parent().unwrap_or(Path::new(""));
        let name = model
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut out = ProjectSummary {
            dir: path_string(dir),
            model: name,
            project: false,
            engine: None,
            files: Vec::new(),
            python: None,
        };
        if let Some(project) = project_of(cx, &model)? {
            let fail = |e: logos_project::ProjectError| CallError::failed(e.to_string());
            out.project = true;
            out.engine = project.engine();
            out.files = project
                .files()
                .map_err(fail)?
                .into_iter()
                .map(|f| FileSummary {
                    path: f.path,
                    role: f.role.as_str().into(),
                    description: f.description,
                    dictionary: f.dictionary,
                    language: f.language,
                })
                .collect();
            out.python = project.python().map_err(fail)?.map(|p| PythonSummary {
                requirements: p.requirements,
                interpreter: p.interpreter,
            });
        }
        Ok(out)
    }
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    /// `ok`, `warning` or `error`.
    pub severity: String,
    /// What was checked: `model`, `file data/map.txt`, `python`, `secret ANTHROPIC_API_KEY`.
    pub subject: String,
    pub message: String,
}

pub struct ProjectCheck;

impl Capability for ProjectCheck {
    const NAME: &'static str = "project.check";
    const DESCRIPTION: &'static str = "Runs logos check on the model's project: input files, output folders, data dictionaries, Python and its packages, secrets, the engine.";
    const CATEGORIES: &'static [Category] = READ;
    type Params = ModelParams;
    type Output = Vec<Finding>;

    fn call(cx: &Context, p: ModelParams) -> Result<Vec<Finding>, CallError> {
        let model = cx.model(p.model.as_deref())?;
        let project = project_of(cx, &model)?.ok_or_else(|| {
            CallError::not_found("the model's folder is not a Logos project (no logos.toml)")
        })?;
        let env = cx.host.environment(project.dir());
        // The version check starts a named interpreter only as the user confirmed it, as a
        // statistical read does.
        let interpreter =
            logos_project::confirmed::interpreter_for(cx.host.confirmations().as_deref(), &project);
        Ok(
            logos_project::check::check_confirmed(&project, env.as_ref(), &interpreter)
                .into_iter()
                .map(|f| Finding {
                    severity: match f.severity {
                        Severity::Ok => "ok",
                        Severity::Warning => "warning",
                        Severity::Error => "error",
                    }
                    .into(),
                    subject: f.subject,
                    message: f.message,
                })
                .collect(),
        )
    }
}

// ------------------------------------------------------------------------------- model

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Code {
    /// The code section, as NetLogo's Code tab shows it.
    pub code: String,
    /// The files named in `__includes`, as written.
    pub includes: Vec<String>,
}

pub struct ModelCode;

impl Capability for ModelCode {
    const NAME: &'static str = "model.code";
    const DESCRIPTION: &'static str =
        "Reads the model's code (the Code tab), with the include files it names.";
    const CATEGORIES: &'static [Category] = READ;
    type Params = ModelParams;
    type Output = Code;

    fn call(cx: &Context, p: ModelParams) -> Result<Code, CallError> {
        let code = code_of(cx, &cx.model(p.model.as_deref())?)?;
        let includes = logos_syntax::structure_of([code.as_str()]).includes;
        Ok(Code { code, includes })
    }
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct InfoText {
    /// The Info tab's Markdown.
    pub info: String,
}

pub struct ModelInfo;

impl Capability for ModelInfo {
    const NAME: &'static str = "model.info";
    const DESCRIPTION: &'static str = "Reads the model's Info tab (Markdown).";
    const CATEGORIES: &'static [Category] = READ;
    type Params = ModelParams;
    type Output = InfoText;

    fn call(cx: &Context, p: ModelParams) -> Result<InfoText, CallError> {
        let info = parse_model(cx, &cx.model(p.model.as_deref())?)?
            .info()
            .map_err(|e| CallError::failed(e.to_string()))?;
        Ok(InfoText { info })
    }
}

pub struct ModelExportNlogox;

impl Capability for ModelExportNlogox {
    const NAME: &'static str = "model.export_nlogox";
    const DESCRIPTION: &'static str = "Exports the model as a `.nlogox` file for NetLogo, with the files it needs next to it (such as `logos-time.nls`) and a report of native-only features that were translated or disabled.";
    const CATEGORIES: &'static [Category] = READ;
    type Params = ModelParams;
    type Output = Exported;

    fn call(cx: &Context, p: ModelParams) -> Result<Exported, CallError> {
        let path = cx.model(p.model.as_deref())?;
        export_nlogox(&path, &|f| cx.host.text(f))
    }
}

pub struct ModelWidgets;

impl Capability for ModelWidgets {
    const NAME: &'static str = "model.widgets";
    const DESCRIPTION: &'static str = "Lists the Interface tab's widgets with their kind, position, size and settings, in file order.";
    const CATEGORIES: &'static [Category] = READ;
    type Params = ModelParams;
    type Output = Vec<Widget>;

    fn call(cx: &Context, p: ModelParams) -> Result<Vec<Widget>, CallError> {
        Ok(parse_model(cx, &cx.model(p.model.as_deref())?)?.typed_widgets())
    }
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Experiment {
    pub index: usize,
    pub name: Option<String>,
    /// The experiment element's attributes as written (repetitions, run order, ...).
    pub attributes: BTreeMap<String, String>,
    /// The elements inside it that hold text (setup, go, metrics, conditions, ...), in order.
    pub parts: Vec<Part>,
    /// The varied variables.
    pub value_sets: Vec<ValueSet>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub element: String,
    pub text: String,
}

pub struct ModelExperiments;

impl Capability for ModelExperiments {
    const NAME: &'static str = "model.experiments";
    const DESCRIPTION: &'static str = "Lists the model's BehaviorSpace experiments with their settings, commands, metrics and varied variables.";
    const CATEGORIES: &'static [Category] = READ;
    type Params = ModelParams;
    type Output = Vec<Experiment>;

    fn call(cx: &Context, p: ModelParams) -> Result<Vec<Experiment>, CallError> {
        let m = parse_model(cx, &cx.model(p.model.as_deref())?)?;
        Ok(m.experiment_elements()
            .iter()
            .enumerate()
            .map(|(index, e)| Experiment {
                index,
                name: m.attribute_value(e, "name"),
                attributes: e
                    .attributes
                    .iter()
                    .filter_map(|a| Some((a.name.clone(), m.attribute_value(e, &a.name)?)))
                    .collect(),
                parts: text_parts(&m, e),
                value_sets: m.experiment_value_sets(index),
            })
            .collect())
    }
}

/// The descendants of `e` that hold only text, in document order.
fn text_parts(m: &Nlogox, e: &logos_nlogox::Element) -> Vec<Part> {
    let mut out = Vec::new();
    for c in e.elements() {
        let has_elements = c.children.iter().any(|n| matches!(n, Node::Element(_)));
        if has_elements {
            out.extend(text_parts(m, c));
        } else if c.content.is_some()
            && let Ok(text) = m.element_text(c)
        {
            out.push(Part {
                element: c.name.clone(),
                text,
            });
        }
    }
    out
}

pub struct ModelOutline;

impl Capability for ModelOutline {
    const NAME: &'static str = "model.outline";
    const DESCRIPTION: &'static str = "Lists the code's declarations and procedures: extensions, includes, globals, breeds, agent variables by owner, procedures and reporters with return types where known.";
    const CATEGORIES: &'static [Category] = READ;
    type Params = ModelParams;
    type Output = Vec<OutlineEntry>;

    fn call(cx: &Context, p: ModelParams) -> Result<Vec<OutlineEntry>, CallError> {
        let code = code_of(cx, &cx.model(p.model.as_deref())?)?;
        Ok(outline(&code, &|e| cx.host.language(e)))
    }
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostics {
    /// Whether NetLogo's compiler checked the code. Without an engine, only Logos's parser
    /// did, and some errors NetLogo would report are missing.
    pub netlogo_checked: bool,
    pub problems: Vec<Problem>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub message: String,
    /// `error`, or `warning` for code that runs but is likely a mistake (a breed standing in
    /// for NetLogo's own patches or observer), with how to fix it in the message.
    pub severity: String,
    /// `netlogo` or `logos`.
    pub origin: String,
    /// The include file the problem is in, as NetLogo names it; absent for the model's code.
    pub file: Option<String>,
    /// From 1, in the code (or the include file).
    pub line: usize,
    /// From 1, in characters.
    pub column: usize,
    pub end_line: usize,
    pub end_column: usize,
}

pub struct ModelDiagnostics;

impl Capability for ModelDiagnostics {
    const NAME: &'static str = "model.diagnostics";
    const DESCRIPTION: &'static str = "Reports the code's compile errors: NetLogo's, from its compiler when an engine is available, and Logos's parser's; and warnings for code that compiles but is likely a mistake, each saying how to fix it. Check it after every change to the code, and fix the warnings too.";
    const CATEGORIES: &'static [Category] = READ;
    type Params = ModelParams;
    type Output = Diagnostics;

    fn call(cx: &Context, p: ModelParams) -> Result<Diagnostics, CallError> {
        let model = cx.model(p.model.as_deref())?;
        let code = code_of(cx, &model)?;
        let netlogo = cx.host.compile(&model, &code);
        let dir = model.parent().unwrap_or(Path::new(""));
        // The include files are parsed with the code, so that with a primitive table the names
        // they define aren't reported as undefined. Only the code's own errors are reported.
        let mut sources = vec![logos_lsp::analysis::Source {
            name: "model".into(),
            code: code.clone(),
        }];
        for inc in &logos_syntax::structure_of([code.as_str()]).includes {
            if let Some(text) = cx.host.text(&dir.join(inc)) {
                sources.push(logos_lsp::analysis::Source {
                    name: inc.clone(),
                    code: text,
                });
            }
        }
        let extensions: Vec<String> = {
            let mut e: Vec<String> =
                logos_syntax::structure_of(sources.iter().map(|s| s.code.as_str()))
                    .extensions
                    .iter()
                    .map(|e| e.to_ascii_lowercase())
                    .collect();
            e.sort();
            e.dedup();
            e
        };
        let analysis = logos_lsp::analysis::Analysis::new(
            sources,
            logos_lsp::program::interface_globals(&read_text(cx, &model)?),
            cx.host.language(&extensions),
        );
        let found = logos_lsp::diagnostics(
            &code,
            netlogo.as_deref().unwrap_or_default(),
            analysis.syntax_errors(0),
        );
        let mut problems: Vec<Problem> = found
            .into_iter()
            .map(|d| {
                // An include file's errors keep NetLogo's UTF-16 offsets into that file.
                let (text, range) = match &d.file {
                    None => (code.clone(), d.range.clone()),
                    Some(f) => {
                        let text = cx.host.text(&dir.join(f)).unwrap_or_default();
                        let map = logos_lsp::text::utf16_to_byte(&text);
                        let r = logos_lsp::text::byte_range(&map, d.range.start, d.range.end);
                        (text, r)
                    }
                };
                let (line, column) = line_col(&text, range.start);
                let (end_line, end_column) = line_col(&text, range.end);
                Problem {
                    message: d.message,
                    severity: "error".into(),
                    origin: match d.origin {
                        logos_lsp::Origin::NetLogo => "netlogo",
                        logos_lsp::Origin::Logos => "logos",
                    }
                    .into(),
                    file: d.file,
                    line,
                    column,
                    end_line,
                    end_column,
                }
            })
            .collect();
        for w in logos_lsp::warnings::warnings(&code) {
            let (line, column) = line_col(&code, w.range.start);
            let (end_line, end_column) = line_col(&code, w.range.end);
            problems.push(Problem {
                message: w.message,
                severity: "warning".into(),
                origin: "logos".into(),
                file: None,
                line,
                column,
                end_line,
                end_column,
            });
        }
        Ok(Diagnostics {
            netlogo_checked: netlogo.is_some(),
            problems,
        })
    }
}

/// A name in the code.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NameParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// A procedure, global, breed (plural) or agent variable, in any case.
    pub name: String,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Symbol {
    /// `procedure`, `global`, `breed` or `variable`.
    pub kind: String,
    /// For an agent variable: `TURTLE`, `PATCH`, `LINK` or a breed's plural name.
    pub owner: Option<String>,
    pub definitions: Vec<Location>,
    /// Uses in procedure bodies, in the model's code and its include files. Uses outside the
    /// code (buttons, monitors, experiments) are not listed. Code that uses extensions needs
    /// NetLogo's primitive table; without it, only definitions are found.
    pub uses: Vec<Location>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Location {
    /// The include file, relative to the model's folder; absent for the model's code.
    pub file: Option<String>,
    /// From 1.
    pub line: usize,
    /// From 1, in characters.
    pub column: usize,
    /// The whole line, without its line break.
    pub text: String,
}

pub struct ModelReferences;

impl Capability for ModelReferences {
    const NAME: &'static str = "model.references";
    const DESCRIPTION: &'static str = "Finds where a procedure, global, breed or agent variable is defined and used in the code and its include files.";
    const CATEGORIES: &'static [Category] = READ;
    type Params = NameParams;
    type Output = Vec<Symbol>;

    fn call(cx: &Context, p: NameParams) -> Result<Vec<Symbol>, CallError> {
        let model = cx.model(p.model.as_deref())?;
        let root = FileKey::Path(logos_lsp::program::normalize(&model));
        let read = |k: &FileKey| k.path().and_then(|p| cx.host.text(p));
        let program = Program::build(root, &read, &|e| cx.host.language(e));
        let dir = model.parent().unwrap_or(Path::new(""));
        let location = |l: &logos_lsp::analysis::Loc| {
            let m = &program.members[l.source];
            let code = &m.view.code;
            let (line, column) = line_col(code, l.range.start);
            Location {
                file: (l.source > 0).then(|| {
                    let p = m.key.path().unwrap_or(Path::new(""));
                    path_string(p.strip_prefix(dir).unwrap_or(p))
                }),
                line,
                column,
                text: code.lines().nth(line - 1).unwrap_or("").to_owned(),
            }
        };
        let keys = program.analysis.keys_named(&p.name);
        if keys.is_empty() {
            return Err(CallError::not_found(format!(
                "the code defines nothing named {}",
                p.name
            )));
        }
        Ok(keys
            .iter()
            .map(|k| {
                let (kind, owner) = match k {
                    Key::Procedure(_) => ("procedure", None),
                    Key::Global(_) => ("global", None),
                    Key::Breed(_) => ("breed", None),
                    Key::Variable(o, _) => ("variable", Some(o.clone())),
                    Key::Local(..) => ("local", None),
                };
                let definitions = program.analysis.definitions(k);
                let uses = program
                    .analysis
                    .uses(k, false)
                    .into_iter()
                    .filter(|u| !definitions.contains(u))
                    .collect::<Vec<_>>();
                Symbol {
                    kind: kind.into(),
                    owner,
                    definitions: definitions.iter().map(location).collect(),
                    uses: uses.iter().map(location).collect(),
                }
            })
            .collect())
    }
}

// ------------------------------------------------------------------------------- secrets

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SecretState {
    pub name: String,
    pub required: bool,
    /// Whether a value is available to runs. The value itself is never returned.
    pub set: bool,
}

pub struct SecretsState;

impl Capability for SecretsState {
    const NAME: &'static str = "secrets.state";
    const DESCRIPTION: &'static str = "Lists the secret names the project declares, required or optional, and whether each is set. Values are never returned.";
    const CATEGORIES: &'static [Category] = READ;
    type Params = ModelParams;
    type Output = Vec<SecretState>;

    fn call(cx: &Context, p: ModelParams) -> Result<Vec<SecretState>, CallError> {
        let model = cx.model(p.model.as_deref())?;
        let Some(project) = project_of(cx, &model)? else {
            return Ok(Vec::new());
        };
        let secrets = project
            .secrets()
            .map_err(|e| CallError::failed(e.to_string()))?;
        let env = cx.host.environment(project.dir());
        let state = |name: &String, required: bool| SecretState {
            name: name.clone(),
            required,
            set: env.has_secret(name),
        };
        Ok(secrets
            .required
            .iter()
            .map(|n| state(n, true))
            .chain(secrets.optional.iter().map(|n| state(n, false)))
            .collect())
    }
}

// ------------------------------------------------------------------------------- settings

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AiState {
    /// The assistant and agent connections.
    pub ai_features: bool,
    /// The LLM bridge, decision APIs, recording and the call log.
    pub gabm_features: bool,
    pub providers: Vec<ProviderState>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProviderState {
    pub kind: ProviderKind,
    pub label: String,
    /// A decision API, used by models only.
    pub decision: bool,
    pub model: Option<String>,
    pub endpoint: Option<String>,
    /// The secret that holds the key; absent for providers that need none.
    pub key_name: Option<String>,
    /// Whether that secret has a value. The value itself is never returned.
    pub key_set: bool,
}

pub struct SettingsAi;

impl Capability for SettingsAi {
    const NAME: &'static str = "settings.ai";
    const DESCRIPTION: &'static str = "Reports the AI and GABM switches and the configured providers, chat models and decision APIs, with whether each key is set. Keys are never returned.";
    const CATEGORIES: &'static [Category] = READ;
    type Params = NoParams;
    type Output = AiState;

    fn call(cx: &Context, _: NoParams) -> Result<AiState, CallError> {
        let ai = cx.host.ai();
        // Provider keys are the user's, not a project's.
        let dir = cx.session.root.clone().unwrap_or_default();
        let env = cx.host.environment(&dir);
        Ok(AiState {
            ai_features: ai.ai_features,
            gabm_features: ai.gabm_features,
            providers: ai
                .providers
                .iter()
                .map(|p| {
                    let key_name = p.key_name();
                    ProviderState {
                        kind: p.kind,
                        label: p.kind.label().into(),
                        decision: p.kind.is_decision(),
                        model: p.model.clone(),
                        endpoint: p.endpoint.clone(),
                        key_set: key_name.as_deref().is_some_and(|k| env.has_secret(k)),
                        key_name,
                    }
                })
                .collect(),
        })
    }
}

pub struct WidgetInferUnbound;

impl Capability for WidgetInferUnbound {
    const NAME: &'static str = "widget.infer_unbound";
    const DESCRIPTION: &'static str = "Detects unbound parameters, commands, and reporters in the model's code and infers widget types and bounds; for a model built from a concept chart, also the sliders, monitors and plots Build code made, with the chart's values, that the Interface doesn't have yet.";
    const CATEGORIES: &'static [Category] = READ;
    type Params = ModelParams;
    type Output = logos_lsp::unbound::UnboundReport;

    fn call(cx: &Context, p: ModelParams) -> Result<logos_lsp::unbound::UnboundReport, CallError> {
        let model_path = cx.model(p.model.as_deref())?;
        let m = parse_model(cx, &model_path)?;
        let code = m.code().unwrap_or_default();
        let struct0 = logos_syntax::structure_of([code.as_str()]);
        let dir = model_path.parent().unwrap_or(Path::new(""));
        let mut extra_sources = Vec::new();
        for inc in &struct0.includes {
            if let Some(t) = cx.host.text(&dir.join(inc)) {
                extra_sources.push(t);
            }
        }
        let mut extensions: Vec<String> = struct0
            .extensions
            .iter()
            .map(|e| e.to_ascii_lowercase())
            .collect();
        extensions.sort();
        extensions.dedup();
        let lang = cx.host.language(&extensions);
        let mut report = logos_lsp::unbound::infer_unbound(&m, &extra_sources, lang.as_deref());
        // The widgets Build code made from the main concept chart, with the chart's values.
        if let Some(f) =
            std::fs::read_to_string(logos_project::flow::charts::main_file(&model_path))
                .ok()
                .and_then(|t| logos_project::flow::FlowFile::parse(&t).ok())
        {
            crate::flow::with_chart_widgets(&mut report, &m, &f);
        }
        Ok(report)
    }
}
