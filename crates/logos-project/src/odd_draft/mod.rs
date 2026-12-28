//! "ODD from the model": the ODD 2020 elements drafted from what
//! Logos can read of a model, for the researcher to check.
//!
//! The rule every sentence here follows: **the draft never states something about the model
//! that Logos didn't read from it.** A sentence is one of three kinds:
//!
//! - a fact read from the model and checked: what the code declares and calls (the code
//!   section and every `__includes` file, in both halves of a dual file), what the Interface's
//!   widgets hold, what the project's files say;
//! - the author's own words, quoted and said to be quoted: the Info tab, the comments in the
//!   code, the Flowchart's settings, the data dictionaries;
//! - a [`TO_WRITE`] line, where only the author can say (what a patch or a tick stands for, the
//!   purpose, the patterns, what a random draw means).
//!
//! Where a fact couldn't be read (an include that couldn't be opened, code that doesn't parse),
//! the draft says so instead of guessing. "Logos found no X" is a statement about what Logos
//! read, and is only written after reading all of the code.
//!
//! The data shape is open: [`Draft`] holds an element's id, title, Markdown and sources, and a
//! protocol with more elements or tables (such as OMF's ODD) adds elements, not changes.

mod paths;
mod program;
mod roles;
mod schedule;

use std::collections::{BTreeSet, HashSet};
use std::path::Path;

use logos_nlogox::{Nlogox, ValueSet, Widget, WidgetData};
use logos_syntax::Target;

use crate::odd::{Drafted, Source};
pub use program::Program;

/// The line that marks what only the model's author can write.
pub const TO_WRITE: &str = "**To write:**";

/// A data file the model reads or the project lists, with what its dictionary says.
#[derive(Debug, Clone, PartialEq)]
pub struct DataFile {
    /// Relative to the model's folder, with `/` separators.
    pub path: String,
    pub description: Option<String>,
    pub source: Option<String>,
    pub retrieved: Option<String>,
    pub license: Option<String>,
    /// `name (unit): description`, from the dictionary's columns.
    pub columns: Vec<String>,
    /// The dictionary file, when there is one.
    pub dictionary: Option<String>,
}

/// A landscape layer the project's `logos.toml` lists.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub name: String,
    pub file: Option<String>,
    pub column: Option<String>,
    pub basis: Option<String>,
    /// The layer's variants (`[landscape.layers.<name>.variants.<key>]`): key and file.
    pub variants: Vec<(String, Option<String>)>,
}

/// What the project's files say that the draft uses.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProjectFacts {
    /// `[landscape.place] patch_size_m` in `logos.toml`.
    pub patch_size_m: Option<f64>,
    pub layers: Vec<Layer>,
    /// The Flowchart's chart setting for what a tick stands for, when the model's main chart
    /// sets one.
    pub tick_unit: Option<String>,
}

/// Everything the draft reads besides the model's own file.
#[derive(Debug, Clone, Default)]
pub struct Gathered {
    /// Each `__includes` file as written, with its text (`None` when it couldn't be read).
    pub includes: Vec<(String, Option<String>)>,
    pub data: Vec<DataFile>,
    pub project: ProjectFacts,
    /// The files in the model's folder, relative to it with `/` separators, to tell which of
    /// them a name the code builds can be.
    pub folder: Vec<String>,
}

/// Reads what the draft needs from beside the model at `path`: its includes, its data files
/// and dictionaries, `logos.toml`'s landscape place and layers, and the Flowchart's tick unit.
pub fn gather(path: &Path, model: &Nlogox) -> Gathered {
    let dir = path.parent().unwrap_or(Path::new("."));
    let code = model.code().unwrap_or_default();
    let mut includes = Vec::new();
    // The files a model includes are named in its own code section (NetLogo reads no
    // `__includes` from an included file), plain half or native.
    let mut names = logos_syntax::structure_of([code.as_str()]).includes;
    let native = logos_syntax::native::view(&code);
    for n in logos_syntax::structure_of([native.code.as_ref()]).includes {
        if !names.contains(&n) {
            names.push(n);
        }
    }
    for n in names {
        includes.push((n.clone(), std::fs::read_to_string(dir.join(&n)).ok()));
    }
    let mut all_code = code.clone();
    for (_, t) in &includes {
        if let Some(t) = t {
            all_code.push('\n');
            all_code.push_str(t);
            all_code.push('\n');
            all_code.push_str(&logos_syntax::native::view(t).code);
        }
    }
    all_code.push('\n');
    all_code.push_str(&native.code);
    let model_name = path
        .file_name()
        .map(|m| m.to_string_lossy().into_owned())
        .unwrap_or_default();
    Gathered {
        data: data_files(dir, &model_name, &all_code),
        project: project_facts(dir, path),
        includes,
        folder: folder_files(dir),
    }
}

/// The files under `dir`, a few folders deep, at most a few thousand.
fn folder_files(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut folders = vec![(dir.to_path_buf(), String::new(), 0)];
    while let Some((folder, prefix, depth)) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(folder) else {
            continue;
        };
        for e in entries.flatten() {
            if out.len() >= 4000 {
                break;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            match e.file_type() {
                Ok(t) if t.is_dir() && depth < 4 && !name.starts_with('.') => {
                    folders.push((e.path(), format!("{prefix}{name}/"), depth + 1));
                }
                Ok(t) if t.is_file() => out.push(format!("{prefix}{name}")),
                _ => {}
            }
        }
    }
    out.sort();
    out
}

/// The input files: those `logos.toml`'s `[[files]]` lists as input when it has a `[project]`,
/// otherwise those detection finds in the code (`code` is the whole program: the model's code,
/// its includes and their native halves), with each one's dictionary (the one the project
/// names, or `X.dictionary.toml` beside `X.csv`).
pub fn data_files(dir: &Path, model: &str, code: &str) -> Vec<DataFile> {
    let listed: Vec<(String, Option<String>, Option<String>)> = match crate::Project::open(dir).ok()
    {
        Some(p) => p
            .files()
            .unwrap_or_default()
            .into_iter()
            .filter(|f| f.role == crate::Role::Input)
            .map(|f| (f.path, f.dictionary, f.description))
            .collect(),
        None => Vec::new(),
    };
    let mut out: Vec<(String, Option<String>, Option<String>)> = listed;
    // Detection over the whole program: a project without `[project]` (or without
    // `logos.toml`) still has its files found, and so do files only an include reads.
    let d = crate::detect::detect(dir, model, code);
    for f in d.files {
        if f.role == Some(crate::Role::Input) && !out.iter().any(|(p, _, _)| *p == f.path) {
            out.push((f.path, None, None));
        }
    }
    out.into_iter()
        .map(|(path, dictionary, description)| {
            // `X.dictionary.toml`, or `X.csv.dictionary.toml`, beside `X.csv`.
            let dictionary = dictionary.or_else(|| {
                [
                    crate::derived::sidecar_of(&path),
                    format!("{path}.dictionary.toml"),
                ]
                .into_iter()
                .find(|beside| dir.join(beside).is_file())
            });
            let text = dictionary
                .as_ref()
                .and_then(|d| std::fs::read_to_string(dir.join(d)).ok());
            let doc: Option<toml_edit::DocumentMut> = text.as_deref().and_then(|t| t.parse().ok());
            let field = |k: &str| {
                doc.as_ref()
                    .and_then(|d| d.get(k))
                    .and_then(|i| i.as_str())
                    .map(str::to_owned)
            };
            let columns = text
                .as_deref()
                .and_then(|t| crate::dictionary::DataDictionary::parse(t).ok())
                .map(|d| {
                    d.columns
                        .iter()
                        .map(|c| {
                            let mut s = format!("`{}`", c.name);
                            if let Some(u) = &c.unit {
                                s.push_str(&format!(" ({u})"));
                            }
                            if let Some(d) = &c.description {
                                s.push_str(&format!(": {d}"));
                            }
                            s
                        })
                        .collect()
                })
                .unwrap_or_default();
            DataFile {
                path,
                description: description.or_else(|| field("description")),
                source: field("source"),
                retrieved: field("retrieved"),
                license: field("license"),
                columns,
                dictionary,
            }
        })
        .collect()
}

/// `logos.toml`'s landscape place and layers, read whether or not the file has a `[project]`,
/// and the main Flowchart's tick unit.
pub fn project_facts(dir: &Path, model: &Path) -> ProjectFacts {
    let mut f = ProjectFacts::default();
    if let Some(doc) = std::fs::read_to_string(dir.join(crate::PROJECT_FILE))
        .ok()
        .and_then(|t| t.parse::<toml_edit::DocumentMut>().ok())
    {
        let landscape = doc.get("landscape");
        f.patch_size_m = landscape
            .and_then(|l| l.get("place"))
            .and_then(|p| p.get("patch_size_m"))
            .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)));
        if let Some(layers) = landscape
            .and_then(|l| l.get("layers"))
            .and_then(|l| l.as_table_like())
        {
            for (name, t) in layers.iter() {
                let s = |k: &str| t.get(k).and_then(|v| v.as_str()).map(str::to_owned);
                let variants = t
                    .get("variants")
                    .and_then(|v| v.as_table_like())
                    .map(|v| {
                        v.iter()
                            .map(|(k, x)| {
                                let file =
                                    x.get("file").and_then(|f| f.as_str()).map(str::to_owned);
                                (k.to_owned(), file)
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                f.layers.push(Layer {
                    name: name.to_owned(),
                    file: s("file"),
                    column: s("column"),
                    basis: s("basis"),
                    variants,
                });
            }
        }
    }
    let chart = crate::flow::charts::main(model).path(model);
    // Only a unit the file writes: a chart without one takes a default nobody chose.
    f.tick_unit = std::fs::read_to_string(chart)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("chart")?.get("timeUnit")?.as_str().map(str::to_owned))
        .filter(|u| !u.trim().is_empty());
    f
}

/// One drafted element.
pub type Draft = Drafted;

fn draft_of(id: &str, title: &str, text: String, sources: &[(&str, &str)]) -> Draft {
    Drafted {
        id: id.to_owned(),
        title: title.to_owned(),
        text: text.trim_end().to_owned(),
        sources: sources.iter().map(|(k, c)| Source::of(k, c)).collect(),
    }
}

/// Names as a Markdown list of code: "`a`, `b`, `c`".
fn codes<S: AsRef<str>>(names: &[S]) -> String {
    names
        .iter()
        .map(|n| format!("`{}`", n.as_ref()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// At most `n` names, then "and N more".
fn some_codes(names: &[String], n: usize) -> String {
    let mut s = codes(&names[..names.len().min(n)]);
    if names.len() > n {
        s.push_str(&format!(" and {} more", names.len() - n));
    }
    s
}

/// The Info tab's "What is it?" section, if it has one, as the lines of a quotation: the whole
/// section, up to the next heading of its level or above.
fn purpose(info: &str) -> Option<String> {
    let level = |l: &str| l.len() - l.trim_start_matches('#').len();
    let mut lines = info.lines().skip_while(|l| {
        let t = l.trim_start_matches('#').trim().to_ascii_lowercase();
        !(l.starts_with('#') && t.starts_with("what is it"))
    });
    let top = level(lines.next()?);
    let section: Vec<&str> = lines
        .take_while(|l| !(l.starts_with('#') && level(l) <= top))
        .collect();
    let first = section.iter().position(|l| !l.trim().is_empty())?;
    let last = section.iter().rposition(|l| !l.trim().is_empty())?;
    Some(
        section[first..=last]
            .iter()
            .map(|l| format!("> {l}").trim_end().to_owned())
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

/// Primitives that draw on NetLogo's random numbers.
const RANDOM: [&str; 15] = [
    "random",
    "random-float",
    "random-normal",
    "random-poisson",
    "random-exponential",
    "random-gamma",
    "random-xcor",
    "random-ycor",
    "random-pxcor",
    "random-pycor",
    "one-of",
    "n-of",
    "up-to-n-of",
    "shuffle",
    "rnd:weighted-one-of",
];

/// Primitives whose first input is the name of a file they read.
const READS: [&str; 18] = [
    "file-open",
    "csv:from-file",
    "import-world",
    "import-pcolors",
    "import-pcolors-rgb",
    "import-drawing",
    "import-a:world",
    "import-a:pcolors",
    "import-a:pcolors-rgb",
    "import-a:drawing",
    "gis:load-dataset",
    "gis:load-coordinate-system",
    "nw:load-graphml",
    "nw:load-matrix",
    "nw:load",
    "bitmap:import",
    "multiplex:import-edgelist",
    "fetch:file",
];

/// Extensions that run code Logos doesn't read, which may read files.
const OPAQUE: [(&str, &str); 4] = [
    ("py", "Python"),
    ("sr", "R"),
    ("r", "R"),
    ("ls", "other NetLogo models"),
];

/// A note for every element when some included file couldn't be read.
fn unread_note(p: &Program) -> String {
    if p.unread.is_empty() {
        return String::new();
    }
    format!(
        "> Logos couldn't open the included file{} {}, so what {} hold{} is missing from this \
         draft.\n\n",
        if p.unread.len() == 1 { "" } else { "s" },
        codes(&p.unread),
        if p.unread.len() == 1 { "it" } else { "they" },
        if p.unread.len() == 1 { "s" } else { "" },
    )
}

/// "(only in the native half)" for a name only one half of a dual file has.
fn half_note(in_plain: bool, in_native: bool, dual: bool) -> &'static str {
    match (dual, in_plain, in_native) {
        (true, false, true) => " (only in the native half, which Logos's native engine runs)",
        (true, true, false) => " (only in the plain half, which NetLogo runs)",
        _ => "",
    }
}

/// A list of variables, each with the comment beside its declaration, merged over the halves.
fn vars_text(lists: &[(&[program::Var], bool)], dual: bool) -> (Vec<String>, String) {
    let mut names: Vec<String> = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for (list, native) in lists {
        for v in list.iter() {
            if seen.contains(&v.name) {
                continue;
            }
            seen.push(v.name.clone());
            let in_plain = lists
                .iter()
                .any(|(l, n)| !n && l.iter().any(|x| x.name == v.name));
            let in_native = lists
                .iter()
                .any(|(l, n)| *n && l.iter().any(|x| x.name == v.name));
            let _ = native;
            let mut line = format!("`{}`{}", v.name, half_note(in_plain, in_native, dual));
            if let Some(c) = &v.comment {
                line.push_str(&format!(" (the code's comment: \"{c}\")"));
            }
            names.push(v.name.clone());
            lines.push(line);
        }
    }
    (names, lines.join("; "))
}

/// Drafts the ODD elements of `model`, with what [`gather`] read beside it and the model's
/// experiments (name, metrics).
pub fn draft(
    model: &Nlogox,
    gathered: &Gathered,
    experiments: &[(String, Vec<String>)],
) -> Vec<Draft> {
    let code = model.code().unwrap_or_default();
    let widgets = model.typed_widgets();
    let interface_globals: Vec<String> = widgets
        .iter()
        .filter_map(|w| w.data.variable())
        .filter(|v| !v.is_empty())
        .map(|v| v.to_ascii_lowercase())
        .collect();
    let program = Program::read(&code, &gathered.includes, &interface_globals);
    let halves = program.halves();
    // Everything of the program as text, for fingerprints: a change in any file or half is a
    // change of the code.
    let all_code: String = halves
        .iter()
        .flat_map(|h| h.files.iter())
        .map(|f| format!("{}\n{}\n", f.name.as_deref().unwrap_or(""), f.text))
        .collect();
    let d = Drafting {
        model,
        gathered,
        experiments,
        widgets,
        interface_globals,
        program: &program,
        halves,
        dual: program.native.is_some(),
        note: unread_note(&program),
        all_code,
        entries: schedule::entries(model),
        display: HashSet::new(),
    };
    let outside = d.widget_and_experiment_words();
    // A procedure draws only when both halves that have it say so.
    let display: HashSet<String> = d
        .halves
        .iter()
        .flat_map(|h| roles::display_only(h, &outside))
        .collect::<HashSet<_>>()
        .into_iter()
        .filter(|p| {
            d.halves
                .iter()
                .filter(|h| h.proc(p).is_some())
                .all(|h| roles::display_only(h, &outside).contains(p))
        })
        .collect();
    let d = Drafting { display, ..d };
    let purpose = d.purpose_and_patterns();
    let entities = d.entities();
    let (process_overview, process) = d.process_overview();
    let design = d.design_concepts();
    let (initialization, init) = d.initialization();
    let input = d.input_data();
    let submodels = d.submodels(&process, &init);
    vec![
        purpose,
        entities,
        process_overview,
        design,
        initialization,
        input,
        submodels,
    ]
}

/// The View's extent (`pxcor` from and to, `pycor` from and to), whether it wraps left to right
/// and top to bottom, and its tick counter label.
type View = (i32, i32, i32, i32, bool, bool, Option<String>);

/// What `draft` reads to write each ODD element: the model and what was gathered beside it,
/// and the program as each half compiles it.
struct Drafting<'a> {
    model: &'a Nlogox,
    gathered: &'a Gathered,
    /// The model's experiments: name, metrics.
    experiments: &'a [(String, Vec<String>)],
    widgets: Vec<Widget>,
    /// The global variables the Interface's widgets set, in lower case.
    interface_globals: Vec<String>,
    program: &'a Program,
    halves: Vec<&'a program::Half>,
    /// Whether the code has a native half beside the plain one.
    dual: bool,
    /// What Logos couldn't read of the code, which each element after the first starts with.
    note: String,
    /// Everything of the program as text, for fingerprints.
    all_code: String,
    /// What the buttons and experiments run.
    entries: Vec<schedule::Entry>,
    /// The procedures (lower case) that only change how the world looks.
    display: HashSet<String>,
}

impl Drafting<'_> {
    /// 1. Purpose and patterns: what the Info tab says the model is.
    fn purpose_and_patterns(&self) -> Draft {
        let info = self.model.info().unwrap_or_default();
        let what = purpose(&info);
        let text = match &what {
            Some(p) => format!(
                "The Info tab's \"What is it?\" section says:\n\n{p}\n\n{TO_WRITE} the model's \
                 purpose and the questions it answers, and the patterns it is meant to reproduce, \
                 by which it can be judged."
            ),
            None => format!(
                "{TO_WRITE} the model's purpose and the questions it answers, and the patterns it \
                 is meant to reproduce, by which it can be judged. (The Info tab has no \"What is \
                 it?\" section to start from.)"
            ),
        };
        draft_of(
            "purpose",
            "Purpose and patterns",
            text,
            &[("info", what.as_deref().unwrap_or_default())],
        )
    }

    /// 2. Entities, state variables and scales.
    fn entities(&self) -> Draft {
        let gathered = self.gathered;
        let halves = &self.halves;
        let mut e = self.declarations();
        let declarations = e.clone();
        // The Interface's inputs.
        let names_used: BTreeSet<String> = halves.iter().flat_map(|h| h.names_used()).collect();
        // Code given as a value (`run "tick"`) can use any name: Logos can't say a name is unused
        // when the model has some.
        let runs: Vec<&str> = ["run", "runresult"]
            .into_iter()
            .filter(|p| halves.iter().any(|h| h.uses(p)))
            .collect();
        let runs_code = !runs.is_empty();
        let other_words = self.widget_and_experiment_words();
        let params = self.interface_inputs(runs_code, &names_used, &other_words);
        if !params.is_empty() {
            e.push_str(&format!(
                "\n**Interface inputs** (widgets that set a global variable), with the values \
                 saved in the file:\n\n{}\n\n{TO_WRITE} which of these are the model's parameters, \
                 what each means, its unit, and how its value was chosen.\n",
                params
                    .iter()
                    .map(|p| format!("- {p}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            ));
        }
        let parameters = params.join("\n");
        // Space.
        let view = self.view();
        let space = self.space(&view);
        // Time.
        let (time, time_source) = self.time(&view, &runs, runs_code, &other_words);
        e.push_str(&space);
        e.push_str(&time);
        let view_source = format!("{view:?} {:?}", gathered.project.patch_size_m);
        draft_of(
            "entities",
            "Entities, state variables and scales",
            e,
            &[
                ("declarations", &declarations),
                ("parameters", &parameters),
                ("view", &view_source),
                ("time", &time_source),
            ],
        )
    }

    /// The agents, their breeds and their variables, and the globals, as the code declares
    /// them, after the note on the code.
    fn declarations(&self) -> String {
        let program = self.program;
        let halves = &self.halves;
        let dual = self.dual;
        let note = &self.note;
        let mut e = note.clone();
        if dual {
            e.push_str(&dual_note(program));
        }
        let breeds = merged_breeds(program);
        let decl =
            |f: fn(&program::Declared) -> &Vec<program::Var>| -> Vec<(&[program::Var], bool)> {
                halves
                    .iter()
                    .enumerate()
                    .map(|(i, h)| (f(&h.declared).as_slice(), i == 1))
                    .collect()
            };
        let (turtle_vars, turtle_text) = vars_text(&decl(|d| &d.turtles_own), dual);
        let (patch_vars, patch_text) = vars_text(&decl(|d| &d.patches_own), dual);
        let (link_vars, link_text) = vars_text(&decl(|d| &d.links_own), dual);
        let (global_vars, global_text) = vars_text(&decl(|d| &d.globals), dual);
        let turtle_breeds: Vec<&BreedInfo> = breeds.iter().filter(|b| !b.link).collect();
        let link_breeds: Vec<&BreedInfo> = breeds.iter().filter(|b| b.link).collect();
        let plain_turtles = self.uses_any(&[
            "create-turtles",
            "crt",
            "create-ordered-turtles",
            "cro",
            "sprout",
        ]);
        if !turtle_vars.is_empty() {
            e.push_str(&format!(
                "- **Turtles**{}: {turtle_text}\n",
                if turtle_breeds.is_empty() {
                    ""
                } else {
                    " (every breed of turtle has these)"
                }
            ));
        } else if turtle_breeds.is_empty() && !plain_turtles.is_empty() {
            e.push_str(&format!(
                "- **Turtles** (made with {}), with no variables of their own\n",
                codes(&plain_turtles)
            ));
        }
        for b in &turtle_breeds {
            e.push_str(&format!(
                "- **{}** (a breed of turtles, declared in {}{})",
                b.name, b.file, b.half
            ));
            if !b.vars.is_empty() {
                e.push_str(&format!(": {}", b.vars));
            }
            e.push('\n');
        }
        let patch_builtins = self.uses_any(&[
            "pcolor",
            "plabel",
            "pxcor",
            "pycor",
            "patches",
            "patch",
            "patch-here",
            "patch-at",
            "patch-ahead",
            "neighbors",
            "neighbors4",
            "diffuse",
            "sprout",
        ]);
        if !patch_vars.is_empty() {
            e.push_str(&format!("- **Patches**: {patch_text}\n"));
        } else if !patch_builtins.is_empty() {
            e.push_str(&format!(
                "- **Patches**, with no variables of their own; the code uses {}\n",
                codes(&patch_builtins)
            ));
        }
        let plain_links = self.uses_any(&[
            "create-link-with",
            "create-links-with",
            "create-link-to",
            "create-links-to",
            "create-link-from",
            "create-links-from",
        ]);
        if !link_vars.is_empty() {
            e.push_str(&format!(
                "- **Links**{}: {link_text}\n",
                if link_breeds.is_empty() {
                    ""
                } else {
                    " (every breed of link has these)"
                }
            ));
        } else if link_breeds.is_empty() && !plain_links.is_empty() {
            e.push_str(&format!(
                "- **Links** (made with {}), with no variables of their own\n",
                codes(&plain_links)
            ));
        }
        // Many link breeds alike (one per layer of a network) are one line.
        let mut groups: Vec<(String, Vec<&BreedInfo>)> = Vec::new();
        for b in &link_breeds {
            let kind = format!(
                "{} links, declared in {}{}",
                if b.directed { "directed" } else { "undirected" },
                b.file,
                b.half
            );
            match groups
                .iter_mut()
                .find(|(k, v)| *k == kind && b.vars.is_empty() && v[0].vars.is_empty())
            {
                Some((_, v)) => v.push(b),
                None => groups.push((kind, vec![b])),
            }
        }
        for (kind, bs) in &groups {
            if bs.len() > 6 {
                let names: Vec<String> = bs.iter().map(|b| b.name.clone()).collect();
                e.push_str(&format!(
                    "- {} breeds of {kind}, with no variables of their own: {}\n",
                    bs.len(),
                    codes(&names)
                ));
                continue;
            }
            for b in bs {
                e.push_str(&format!("- **{}** ({kind})", b.name));
                if !b.vars.is_empty() {
                    e.push_str(&format!(": {}", b.vars));
                }
                e.push('\n');
            }
        }
        if !global_vars.is_empty() {
            e.push_str(&format!(
                "- **Globals** (the observer's variables): {global_text}\n"
            ));
        }
        let mut rows: Vec<(String, String)> = Vec::new();
        rows.extend(turtle_vars.iter().map(|v| (v.clone(), "turtles".into())));
        for b in &turtle_breeds {
            rows.extend(b.var_names.iter().map(|v| (v.clone(), b.name.clone())));
        }
        rows.extend(patch_vars.iter().map(|v| (v.clone(), "patches".into())));
        rows.extend(link_vars.iter().map(|v| (v.clone(), "links".into())));
        for b in &link_breeds {
            rows.extend(b.var_names.iter().map(|v| (v.clone(), b.name.clone())));
        }
        rows.extend(global_vars.iter().map(|v| (v.clone(), "observer".into())));
        e.push_str(&self.state_table(&rows));
        e
    }

    /// The state variables as a table for the author to fill in: whose each is and where the
    /// code sets it, with its type, unit, range and whether it changes left to write.
    fn state_table(&self, rows: &[(String, String)]) -> String {
        if rows.is_empty() {
            return String::new();
        }
        let mut t = format!(
            "\n**State variables.** {TO_WRITE} the type, unit and range of each, and whether it is \
             static or changes during a run.\n\n\
             | Variable | Of | Set in | Type | Unit | Range | Static or dynamic |\n\
             |---|---|---|---|---|---|---|\n"
        );
        for (name, of) in rows {
            let mut setters: Vec<String> = Vec::new();
            for h in &self.halves {
                for p in setters_of(h, name) {
                    if !setters.contains(&p) {
                        setters.push(p);
                    }
                }
            }
            let set_in = if setters.is_empty() {
                "no `set` found".to_owned()
            } else {
                some_codes(&setters, 4)
            };
            t.push_str(&format!("| `{name}` | {of} | {set_in} |  |  |  |  |\n"));
        }
        t
    }

    /// Those of `prims` that some half of the code uses.
    fn uses_any(&self, prims: &[&str]) -> Vec<String> {
        prims
            .iter()
            .filter(|p| self.halves.iter().any(|h| h.uses(p)))
            .map(|p| (*p).to_owned())
            .collect()
    }

    /// The words of the code in the widgets and the experiments.
    fn widget_and_experiment_words(&self) -> BTreeSet<String> {
        let model = self.model;
        let widgets = &self.widgets;
        let widget_code: String = widgets
            .iter()
            .filter_map(|w| match &w.data {
                WidgetData::Button { source, .. } | WidgetData::Monitor { source, .. } => {
                    Some(source.clone())
                }
                WidgetData::Plot {
                    setup,
                    update,
                    pens,
                    ..
                } => Some(format!(
                    "{setup} {update} {}",
                    pens.iter()
                        .map(|p| format!("{} {}", p.setup, p.update))
                        .collect::<Vec<_>>()
                        .join(" ")
                )),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(" ");
        let experiment_code: String = model
            .experiment_elements()
            .iter()
            .map(|x| model.element_text(x).unwrap_or_default())
            .collect::<Vec<_>>()
            .join(" ");
        words(&format!("{widget_code} {experiment_code}"))
    }

    /// A line for each Interface input: its widget, its saved value, the procedures that set
    /// it, and whether any code reads it.
    fn interface_inputs(
        &self,
        runs_code: bool,
        names_used: &BTreeSet<String>,
        other_words: &BTreeSet<String>,
    ) -> Vec<String> {
        let widgets = &self.widgets;
        let halves = &self.halves;
        let mut params: Vec<String> = Vec::new();
        for w in widgets {
            let Some(var) = w.data.variable().filter(|v| !v.is_empty()) else {
                continue;
            };
            let lower = var.to_ascii_lowercase();
            let mut line = match &w.data {
                WidgetData::Slider {
                    min,
                    max,
                    step,
                    value,
                    units,
                    ..
                } => {
                    let mut s = format!(
                        "`{var}`: a slider from {} to {} in steps of {}, saved at {}",
                        min.trim(),
                        max.trim(),
                        step.trim(),
                        number(*value)
                    );
                    if let Some(u) = units.as_ref().filter(|u| !u.trim().is_empty()) {
                        s.push_str(&format!(
                            " (its units, as the slider shows them: \"{}\")",
                            u.trim()
                        ));
                    }
                    s
                }
                WidgetData::Switch { on, .. } => format!(
                    "`{var}`: a switch, saved {}",
                    if *on { "on" } else { "off" }
                ),
                WidgetData::Chooser {
                    choices, current, ..
                } => format!(
                    "`{var}`: a chooser of {}; saved at {}",
                    choices
                        .iter()
                        .map(|c| format!("\"{}\"", c.label))
                        .collect::<Vec<_>>()
                        .join(", "),
                    choices
                        .get(*current)
                        .map(|c| format!("\"{}\"", c.label))
                        .unwrap_or_default()
                ),
                WidgetData::Input {
                    value, input_type, ..
                } => format!(
                    "`{var}`: an input box ({}), saved as \"{}\"",
                    input_type.trim().to_ascii_lowercase(),
                    short_value(value)
                ),
                _ => continue,
            };
            let setters: Vec<String> =
                halves
                    .iter()
                    .flat_map(|h| setters_of(h, &lower))
                    .fold(Vec::new(), |mut acc, p| {
                        if !acc.contains(&p) {
                            acc.push(p);
                        }
                        acc
                    });
            if !setters.is_empty() {
                line.push_str(&format!(
                    ". The code also sets it (in {}), so the value a run uses can differ from the \
                     saved one",
                    some_codes(&setters, 4)
                ));
            }
            if !runs_code && !names_used.contains(&lower) && !other_words.contains(&lower) {
                line.push_str(
                    ". No code of the model reads it (Logos looked in the code, the included \
                     files, the widgets and the experiments)",
                );
            }
            let readers: Vec<String> = halves.iter().flat_map(|h| readers_of(h, &lower)).collect();
            if !readers.is_empty()
                && !runs_code
                && !other_words.contains(&lower)
                && readers.iter().all(|p| self.display.contains(p))
            {
                line.push_str(". Only procedures that change how the world looks read it");
            }
            params.push(line);
        }
        params
    }

    /// The View: its extent in patches, its wrapping, and its tick counter label.
    fn view(&self) -> Option<View> {
        let widgets = &self.widgets;
        widgets.iter().find_map(|w| match &w.data {
            WidgetData::View {
                min_pxcor,
                max_pxcor,
                min_pycor,
                max_pycor,
                wrap_x,
                wrap_y,
                tick_counter_label,
                ..
            } => Some((
                *min_pxcor,
                *max_pxcor,
                *min_pycor,
                *max_pycor,
                *wrap_x,
                *wrap_y,
                tick_counter_label.clone(),
            )),
            _ => None,
        })
    }

    /// The world's extent and edges, from the View and the project's patch size.
    fn space(&self, view: &Option<View>) -> String {
        let gathered = self.gathered;
        let mut space = String::new();
        if let Some((x0, x1, y0, y1, wx, wy, _)) = view {
            let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
            space.push_str(&format!(
                "\n**Space.** NetLogo's world for this model is {w} × {h} patches (from the View: \
                 `pxcor` {x0} to {x1}, `pycor` {y0} to {y1}), {}.",
                match (wx, wy) {
                    (true, true) => "wrapping at every edge (a torus)",
                    (false, false) => "not wrapping at any edge",
                    (true, false) => "wrapping left to right only",
                    (false, true) => "wrapping top to bottom only",
                }
            ));
            if let Some(size) = gathered.project.patch_size_m {
                space.push_str(&format!(
                    " The project's `logos.toml` gives a patch size of {} m (`[landscape.place] \
                     patch_size_m`), so the world is {} km × {} km.",
                    number(size),
                    number_dp(size * w as f64 / 1000.0, 2),
                    number_dp(size * h as f64 / 1000.0, 2),
                ));
            }
            space.push_str(&format!(
                " {TO_WRITE} whether the model uses space, and if it does, what a patch stands for \
                 and why this extent and resolution.\n"
            ));
        } else {
            space.push_str(&format!(
                "\n**Space.** {TO_WRITE} whether the model uses space (the model has no View).\n"
            ));
        }
        space
    }

    /// What advances the tick counter, and what a tick is called; with its source for the
    /// fingerprint.
    fn time(
        &self,
        view: &Option<View>,
        runs: &[&str],
        runs_code: bool,
        other_words: &BTreeSet<String>,
    ) -> (String, String) {
        let gathered = self.gathered;
        let halves = &self.halves;
        let mut time = String::from("\n**Time.** ");
        let tickers: Vec<String> = halves
            .iter()
            .flat_map(|h| {
                let mut v = h.users_of("tick");
                v.extend(h.users_of("tick-advance"));
                v
            })
            .fold(Vec::new(), |mut acc, p| {
                if !acc.contains(&p) {
                    acc.push(p);
                }
                acc
            });
        let widget_ticks = other_words.contains("tick") || other_words.contains("tick-advance");
        if tickers.is_empty() && !widget_ticks {
            time.push_str(
                "Logos found no `tick` or `tick-advance` in the code, the widgets or the \
                 experiments",
            );
            if runs_code {
                time.push_str(&format!(
                    "; the code also runs code given as a value ({}), which Logos can't read. ",
                    codes(runs)
                ));
            } else {
                time.push_str(", so the tick counter never advances. ");
            }
        } else {
            if !tickers.is_empty() {
                time.push_str(&format!(
                    "The tick counter advances in {}",
                    some_codes(&tickers, 6)
                ));
            } else {
                time.push_str(
                    "The tick counter advances only in the code of a widget or experiment",
                );
            }
            if tickers == ["go"]
                && !widget_ticks
                && !runs_code
                && halves.iter().all(|h| ticks_once_in_go(h))
            {
                time.push_str(", which calls `tick` once, outside any condition or loop");
                if halves
                    .iter()
                    .any(|h| h.users_of("stop").iter().any(|p| p == "go"))
                {
                    time.push_str(
                        ", so each run of `go` that doesn't stop before it is one tick (`go` can \
                         `stop`)",
                    );
                } else {
                    time.push_str(", so one tick is one run of `go`");
                }
            }
            time.push_str(". ");
        }
        if let Some((.., Some(label))) = view
            && !label.trim().is_empty()
            && !label.trim().eq_ignore_ascii_case("ticks")
        {
            time.push_str(&format!(
                "The View labels the tick counter \"{}\". ",
                label.trim()
            ));
        }
        if let Some(u) = &gathered.project.tick_unit {
            time.push_str(&format!(
                "The Flowchart's chart settings say a tick is a \"{}\". ",
                u.trim()
            ));
        }
        time.push_str(&format!(
            "{TO_WRITE} what a tick stands for, how long a run lasts, and why.\n"
        ));
        let time_source = format!(
            "{tickers:?} {widget_ticks} {:?}",
            gathered.project.tick_unit
        );
        (time, time_source)
    }

    /// 3. Process overview and scheduling: what the buttons and experiments run, other than
    ///    setup; with that schedule.
    fn process_overview(&self) -> (Draft, schedule::Listed) {
        let interface_globals = &self.interface_globals;
        let program = self.program;
        let note = &self.note;
        let entries = &self.entries;
        let process_entries: Vec<&schedule::Entry> = entries.iter().filter(|x| !x.setup).collect();
        let process = schedules(program, &process_entries, interface_globals, &self.display);
        let mut p = note.clone();
        if process_entries.is_empty() {
            p.push_str(&format!(
                "{TO_WRITE} the order in which the model's processes run. (Logos found no button \
                 or experiment that runs code other than setup.)"
            ));
        } else {
            p.push_str(&process.text);
            p.push_str(&format!(
                "\n\n{TO_WRITE} what each step stands for, which state variables it changes, and \
                 why the processes run in this order."
            ));
        }
        let draft = draft_of(
            "process",
            "Process overview and scheduling",
            p,
            &[("schedule", &process.text)],
        );
        (draft, process)
    }

    /// 4. Design concepts: what the code draws at random, and what the model records.
    fn design_concepts(&self) -> Draft {
        let model = self.model;
        let experiments = self.experiments;
        let widgets = &self.widgets;
        let program = self.program;
        let halves = &self.halves;
        let note = &self.note;
        let mut d = note.clone();
        d.push_str("**Stochasticity.** ");
        // The procedures whose draws are all kept out of the model's random numbers.
        let outside = self.widget_and_experiment_words();
        let local_procs: Vec<HashSet<String>> = halves
            .iter()
            .map(|h| roles::always_local(h, &outside))
            .collect();
        // A procedure's name, saying so when what it uses `prim` for is inside
        // `with-local-randomness` in every half that has it.
        let marked = |name: &String, prim: &str| {
            let local = halves
                .iter()
                .zip(&local_procs)
                .filter(|(h, _)| h.users_of(prim).contains(name))
                .all(|(h, l)| roles::uses_locally(h, l, name, prim));
            format!(
                "`{name}`{}",
                if local {
                    " (only inside `with-local-randomness`)"
                } else {
                    ""
                }
            )
        };
        let listed = |names: &[String], prim: &str| {
            let mut s = names
                .iter()
                .take(4)
                .map(|n| marked(n, prim))
                .collect::<Vec<_>>()
                .join(", ");
            if names.len() > 4 {
                s.push_str(&format!(" and {} more", names.len() - 4));
            }
            s
        };
        let mut random_uses: Vec<String> = Vec::new();
        for prim in RANDOM {
            let users: Vec<String> =
                halves
                    .iter()
                    .flat_map(|h| h.users_of(prim))
                    .fold(Vec::new(), |mut acc, p| {
                        if !acc.contains(&p) {
                            acc.push(p);
                        }
                        acc
                    });
            if halves.iter().any(|h| h.uses(prim)) {
                random_uses.push(if users.is_empty() {
                    format!("`{prim}`")
                } else {
                    format!("`{prim}` (in {})", listed(&users, prim))
                });
            }
        }
        let creators: Vec<String> = halves
            .iter()
            .flat_map(|h| h.breed_prims())
            .filter(|(pat, _)| pat == "create-<breeds>" || pat == "sprout-<breeds>")
            .map(|(pat, b)| pat.replace("<breeds>", &b.to_ascii_lowercase()))
            .chain(self.uses_any(&["create-turtles", "crt", "sprout"]))
            .fold(Vec::new(), |mut acc, p| {
                if !acc.contains(&p) {
                    acc.push(p);
                }
                acc
            });
        if random_uses.is_empty() {
            d.push_str(&format!(
                "Logos found none of NetLogo's random reporters ({}) in the code.",
                codes(&RANDOM[..RANDOM.len() - 1])
            ));
        } else {
            d.push_str(&format!(
                "The code draws random numbers with {}.",
                random_uses.join("; ")
            ));
        }
        if !creators.is_empty() {
            d.push_str(&format!(
                " {} draw{} a random heading and color for each new turtle (before any code of the \
                 model sets them).",
                codes(&creators),
                if creators.len() == 1 { "s" } else { "" }
            ));
        }
        let asks = agentset_asks(program);
        if !asks.is_empty() {
            d.push_str(&format!(
                " The code asks sets of agents to act (an `ask` of a breed or of an agentset \
                 primitive, in {}); NetLogo takes the members of a set in a new random order each \
                 time.",
                listed(&asks, "ask")
            ));
        }
        let seeds: Vec<String> =
            halves
                .iter()
                .flat_map(|h| h.users_of("random-seed"))
                .fold(Vec::new(), |mut acc, p| {
                    if !acc.contains(&p) {
                        acc.push(p);
                    }
                    acc
                });
        if !seeds.is_empty() {
            d.push_str(&format!(
                " The code sets the random seed (`random-seed`, in {}).",
                listed(&seeds, "random-seed")
            ));
        }
        let local: Vec<String> = halves
            .iter()
            .flat_map(|h| h.users_of("with-local-randomness"))
            .fold(Vec::new(), |mut acc, p| {
                if !acc.contains(&p) {
                    acc.push(p);
                }
                acc
            });
        if !local.is_empty() {
            d.push_str(&format!(
                " `with-local-randomness` (in {}) keeps the random draws inside it from changing \
                 the random numbers the rest of the model gets.",
                some_codes(&local, 4)
            ));
        }
        d.push_str(&format!(
            " {TO_WRITE} what each random element stands for, and whether it matters to the \
             results.\n\n**Observation.** "
        ));
        let observed = observed_by(&all_experiments(model, experiments));
        let settings = experiment_settings(model);
        let monitors: Vec<String> = widgets
            .iter()
            .filter_map(|w| match &w.data {
                WidgetData::Monitor { source, .. } => Some(
                    w.display
                        .clone()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| source.trim().to_owned()),
                ),
                _ => None,
            })
            .filter(|s| !s.trim().is_empty())
            .map(|s| format!("\"{}\"", s.trim()))
            .collect();
        let plots: Vec<String> = widgets
            .iter()
            .filter_map(|w| match &w.data {
                WidgetData::Plot { .. } => w.display.clone(),
                _ => None,
            })
            .filter(|s| !s.trim().is_empty())
            .map(|s| format!("\"{}\"", s.trim()))
            .collect();
        if observed.is_empty() {
            d.push_str(if all_experiments(model, experiments).is_empty() {
                "The model has no BehaviorSpace experiments."
            } else {
                "No experiment of the model records metrics."
            });
        } else {
            d.push_str(&format!("{}.", observed.join(". ")));
        }
        if !monitors.is_empty() {
            d.push_str(&format!(
                " The Interface has monitors labeled {}.",
                monitors.join(", ")
            ));
        }
        if !plots.is_empty() {
            d.push_str(&format!(" Its plots are titled {}.", plots.join(", ")));
        }
        if !settings.is_empty() {
            d.push_str(&format!(
                "\n\n**Experiments.** What the model's BehaviorSpace experiments run:\n\n{}",
                settings.join("\n")
            ));
        }
        d.push_str(&format!(
            "\n\n{TO_WRITE} what is observed to answer the model's questions, and how.\n\n{TO_WRITE} \
             the basic principles, and those of emergence, adaptation, objectives, learning, \
             prediction, sensing, interaction and collectives that apply. Logos can't tell these \
             from the code.\n"
        ));
        let outputs = format!("{monitors:?} {plots:?}");
        draft_of(
            "design",
            "Design concepts",
            d,
            &[
                (
                    "primitives",
                    &format!("{random_uses:?} {creators:?} {asks:?} {seeds:?} {local:?}"),
                ),
                (
                    "metrics",
                    &format!("{}\n{}", observed.join("\n"), settings.join("\n")),
                ),
                ("outputs", &outputs),
            ],
        )
    }

    /// 5. Initialization: what setup runs and the inputs it reads; with that schedule.
    fn initialization(&self) -> (Draft, schedule::Listed) {
        let interface_globals = &self.interface_globals;
        let program = self.program;
        let halves = &self.halves;
        let note = &self.note;
        let entries = &self.entries;
        let setup_entries: Vec<&schedule::Entry> = entries.iter().filter(|x| x.setup).collect();
        let init = schedules(program, &setup_entries, interface_globals, &self.display);
        let mut i = note.clone();
        let read_inputs: Vec<String> = halves
            .iter()
            .flat_map(|h| schedule::globals_read(h, &init.procedures, interface_globals))
            .fold(Vec::new(), |mut acc, p| {
                if !acc.contains(&p) {
                    acc.push(p);
                }
                acc
            });
        if setup_entries.is_empty() {
            i.push_str(&format!(
                "{TO_WRITE} how a run starts. (Logos found no button that calls `setup` and no \
                 experiment with setup commands.)"
            ));
        } else {
            i.push_str(&schedule::summarize_conditions(&init.text));
            if !read_inputs.is_empty() {
                i.push_str(&format!(
                    "\n\nThese procedures, and the procedures and reporters they call, use the \
                     Interface inputs {}.",
                    codes(&read_inputs)
                ));
            }
            i.push_str(&format!(
                "\n\n{TO_WRITE} the initial state: the values and data it starts from, and whether \
                 it is the same in every run or varies, and why."
            ));
        }
        let draft = draft_of(
            "initialization",
            "Initialization",
            i,
            &[
                ("schedule", &init.text),
                ("parameters", &format!("{read_inputs:?}")),
            ],
        );
        (draft, init)
    }

    /// 6. Input data: the files the code reads, and the project's data and landscape layers.
    fn input_data(&self) -> Draft {
        let gathered = self.gathered;
        let program = self.program;
        let halves = &self.halves;
        let note = &self.note;
        let mut input = note.clone();
        let (reads, built) = file_reads(program, &gathered.folder);
        if reads.is_empty() {
            input.push_str(&format!(
                "Logos found no primitive that reads a file in the code ({} and the like).\n",
                codes(&READS[..4])
            ));
        } else {
            input.push_str("The code reads files:\n\n");
            for r in &reads {
                input.push_str(&format!("- {r}\n"));
            }
        }
        let extensions: BTreeSet<String> = halves
            .iter()
            .flat_map(|h| {
                h.structure
                    .extensions
                    .iter()
                    .map(|x| x.to_ascii_lowercase())
            })
            .collect();
        let opaque: Vec<String> = OPAQUE
            .iter()
            .filter(|(x, _)| extensions.contains(*x))
            .map(|(x, what)| format!("`{x}` (it runs {what})"))
            .collect();
        if !opaque.is_empty() {
            input.push_str(&format!(
                "\nThe model uses the extension{} {}, whose code Logos doesn't read; it may read \
                 files too.\n",
                if opaque.len() == 1 { "" } else { "s" },
                opaque.join(", ")
            ));
        }
        let strings: Vec<(String, String)> = string_literals(program);
        if !gathered.data.is_empty() {
            input.push_str("\nData files of the project, with what their dictionaries say:\n\n");
            for f in &gathered.data {
                input.push_str(&format!("- `{}`", f.path));
                if let Some(desc) = &f.description {
                    input.push_str(&format!(": {desc}"));
                }
                let mut from = Vec::new();
                if let Some(s) = &f.source {
                    from.push(format!("source: {s}"));
                }
                if let Some(r) = &f.retrieved {
                    from.push(format!("retrieved {r}"));
                }
                if let Some(l) = &f.license {
                    from.push(format!("license: {l}"));
                }
                if !from.is_empty() {
                    input.push_str(&format!(" ({})", from.join("; ")));
                }
                if !f.columns.is_empty() {
                    input.push_str(&format!(". Columns: {}", f.columns.join("; ")));
                }
                if f.dictionary.is_none() {
                    input.push_str(". It has no data dictionary");
                }
                let base = f.path.rsplit('/').next().unwrap_or(&f.path);
                let mut named: Vec<String> = strings
                    .iter()
                    .filter(|(s, _)| s.contains(base))
                    .map(|(_, p)| p.clone())
                    .fold(Vec::new(), |mut acc, p| {
                        if !acc.contains(&p) {
                            acc.push(p);
                        }
                        acc
                    });
                named.extend(built.iter().filter(|n| paths::matches(n, &f.path)).cloned());
                if named.is_empty() {
                    input.push_str(". Logos found no string in the code that names this file");
                }
                input.push('\n');
            }
        }
        if !gathered.project.layers.is_empty() {
            input.push_str(&format!(
                "\nThe project's `logos.toml` lists {} landscape layer{}: {}.\n",
                gathered.project.layers.len(),
                if gathered.project.layers.len() == 1 {
                    ""
                } else {
                    "s"
                },
                gathered
                    .project
                    .layers
                    .iter()
                    .map(|l| {
                        let mut s = format!("`{}`", l.name);
                        let mut parts = Vec::new();
                        if let Some(f) = &l.file {
                            parts.push(format!("from `{f}`"));
                        }
                        if let Some(c) = &l.column {
                            parts.push(format!("column `{c}`"));
                        }
                        if let Some(b) = &l.basis {
                            parts.push(format!("basis \"{b}\""));
                        }
                        for (k, f) in &l.variants {
                            parts.push(match f {
                                Some(f) => format!("variant `{k}` from `{f}`"),
                                None => format!("variant `{k}`"),
                            });
                        }
                        if !parts.is_empty() {
                            s.push_str(&format!(" ({})", parts.join(", ")));
                        }
                        s
                    })
                    .collect::<Vec<_>>()
                    .join("; ")
            ));
        }
        input.push_str(&format!(
            "\n{TO_WRITE} which inputs change over time and drive the model (the input data of \
             this element), which only set the initial state (Initialization), and which are used \
             only to judge the model; and where each comes from.\n"
        ));
        let dictionaries = format!("{:?} {:?}", gathered.data, gathered.project.layers);
        draft_of(
            "input",
            "Input data",
            input,
            &[
                ("dictionaries", &dictionaries),
                ("primitives", &format!("{reads:?} {opaque:?}")),
            ],
        )
    }

    /// 7. Submodels: each procedure, by file, with what its comments say.
    fn submodels(&self, process: &schedule::Listed, init: &schedule::Listed) -> Draft {
        let program = self.program;
        let halves = &self.halves;
        let dual = self.dual;
        let note = &self.note;
        let all_code = &self.all_code;
        let mut s = note.clone();
        let mut listed: Vec<String> = Vec::new();
        let mut lines: Vec<String> = Vec::new();
        // Listed by what runs each procedure, which is what a reader looks for.
        const ROLES: [&str; 5] = [
            "Run by setup",
            "Run by go and the other buttons and experiments",
            "Reporters (values computed for the steps above)",
            "Only change how the world looks",
            "Not reached from a button or experiment",
        ];
        let mut by_role: [Vec<String>; 5] = Default::default();
        let file_count = program.plain.files.len();
        let mut total = 0;
        for (hi, h) in halves.iter().enumerate() {
            for proc in &h.procs {
                if listed.contains(&proc.name) {
                    continue;
                }
                listed.push(proc.name.clone());
                total += 1;
                let in_plain = program.plain.proc(&proc.name).is_some();
                let in_native = program
                    .native
                    .as_ref()
                    .is_some_and(|n| n.proc(&proc.name).is_some());
                let _ = hi;
                let describe = |proc: &program::Proc| {
                    let mut d = String::new();
                    if proc.reporter {
                        d.push_str(" (reporter)");
                    }
                    if !proc.args.is_empty() {
                        d.push_str(&format!(" with inputs {}", codes(&proc.args)));
                    }
                    let quotes: Vec<String> = [
                        ("the comment above it says", &proc.comment),
                        ("the comment on its `to` line says", &proc.header_comment),
                        (
                            "the comment at the start of its body says",
                            &proc.body_comment,
                        ),
                    ]
                    .iter()
                    .filter(|(_, c)| !c.is_empty())
                    .map(|(what, c)| format!("{what} \"{c}\""))
                    .collect();
                    if !quotes.is_empty() {
                        d.push_str(&format!(": {}", quotes.join("; ")));
                    }
                    d
                };
                // A procedure both halves define differently (its inputs or comments) is given as
                // each half has it.
                let other = program
                    .native
                    .as_ref()
                    .and_then(|n| n.proc(&proc.name))
                    .filter(|_| in_plain)
                    .map(describe)
                    .filter(|d| *d != describe(proc));
                let line = match other {
                    Some(native) => format!(
                        "- `{0}`{1} *(NetLogo, the plain half)*\n- `{0}`{native} *(Logos's native \
                         engine, the native half)*",
                        proc.name,
                        describe(proc)
                    ),
                    None => format!(
                        "- `{}`{}{}",
                        proc.name,
                        half_note(in_plain, in_native, dual),
                        describe(proc)
                    ),
                };
                let role = if self.display.contains(&proc.name) {
                    3
                } else if proc.reporter {
                    2
                } else if process.procedures.contains(&proc.name) {
                    1
                } else if init.procedures.contains(&proc.name) {
                    0
                } else {
                    4
                };
                let file = h.files[proc.file].label();
                let line = if file_count == 1 {
                    line
                } else {
                    let file = file.replace("the model's code", "the model's code section");
                    format!("{line} *(in {file})*")
                };
                by_role[role].push(line.clone());
                lines.push(line);
            }
        }
        if total == 0 {
            s.push_str("The model has no procedures.\n");
        } else {
            s.push_str(&format!(
                "The model has {total} procedure{} in {file_count} file{} of code{}.\n",
                if total == 1 { "" } else { "s" },
                if file_count == 1 { "" } else { "s" },
                if dual {
                    " (the two halves together)"
                } else {
                    ""
                }
            ));
            if lines.iter().any(|l| l.contains(" says \"")) {
                s.push_str(
                    "Comments are quoted as the code has them; Logos hasn't checked them against \
                     what the code does.\n",
                );
            }
            for (role, procs) in ROLES.iter().zip(&by_role) {
                if !procs.is_empty() {
                    s.push_str(&format!("\n**{role}:**\n\n{}\n", procs.join("\n")));
                }
            }
        }
        let problems = parse_problems(program, process, init);
        if !problems.is_empty() {
            s.push_str(&format!(
                "\nLogos couldn't read all of the code, so parts of this draft may be missing: \
                 {}.\n",
                problems.join("; ")
            ));
        }
        s.push_str(&format!(
            "\n{TO_WRITE} each submodel of the process overview: its equations or rules, its \
             parameters and their values, and why it is designed so.\n"
        ));
        draft_of(
            "submodels",
            "Submodels",
            s,
            &[("procedures", &lines.join("\n")), ("code", all_code)],
        )
    }
}

/// The process overview's schedule alone, for a notebook's ODD template: what the buttons and
/// experiments other than setup run, nested; `None` when nothing does.
pub fn process_schedule(model: &Nlogox, gathered: &Gathered) -> Option<String> {
    let code = model.code().unwrap_or_default();
    let interface_globals: Vec<String> = model
        .typed_widgets()
        .iter()
        .filter_map(|w| w.data.variable())
        .filter(|v| !v.is_empty())
        .map(|v| v.to_ascii_lowercase())
        .collect();
    let program = Program::read(&code, &gathered.includes, &interface_globals);
    let entries = schedule::entries(model);
    let process: Vec<&schedule::Entry> = entries.iter().filter(|x| !x.setup).collect();
    (!process.is_empty())
        .then(|| schedules(&program, &process, &interface_globals, &HashSet::new()).text)
}

/// A number as NetLogo would show it: no ".0" for whole numbers.
fn number(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        format!("{}", x as i64)
    } else {
        format!("{x}")
    }
}

fn number_dp(x: f64, dp: usize) -> String {
    let s = format!("{x:.dp$}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.to_owned()
}

fn short_value(v: &str) -> String {
    program::short(&v.split_whitespace().collect::<Vec<_>>().join(" "), 60)
}

/// The lower-case words of some code, outside strings and comments.
fn words(code: &str) -> BTreeSet<String> {
    let (tokens, _) = logos_syntax::lex(code);
    tokens
        .iter()
        .filter(|t| t.kind == logos_syntax::SyntaxKind::IDENT)
        .map(|t| code[t.span.clone()].to_ascii_lowercase())
        .collect()
}

struct BreedInfo {
    name: String,
    link: bool,
    directed: bool,
    file: String,
    half: &'static str,
    vars: String,
    var_names: Vec<String>,
}

/// The breeds of both halves, each with its variables (merged over the halves).
fn merged_breeds(p: &Program) -> Vec<BreedInfo> {
    let halves = p.halves();
    let dual = p.native.is_some();
    let mut out: Vec<BreedInfo> = Vec::new();
    for h in &halves {
        for b in &h.structure.breeds {
            let name = b.name.to_ascii_lowercase();
            if out.iter().any(|x| x.name == name) {
                continue;
            }
            let in_half = |h: Option<&program::Half>| {
                h.is_some_and(|h| {
                    h.structure
                        .breeds
                        .iter()
                        .any(|x| x.name.eq_ignore_ascii_case(&name))
                })
            };
            let lists: Vec<(&[program::Var], bool)> = halves
                .iter()
                .enumerate()
                .filter_map(|(i, h)| {
                    h.declared
                        .breed_owns
                        .iter()
                        .find(|(n, _)| *n == name)
                        .map(|(_, v)| (v.as_slice(), i == 1))
                })
                .collect();
            let (var_names, vars) = vars_text(&lists, dual);
            let file = h
                .declared
                .breed_files
                .get(&name)
                .map(|&i| h.files[i].label())
                .unwrap_or_else(|| "the code".into());
            out.push(BreedInfo {
                link: b.is_link,
                directed: b.directed,
                half: half_note(in_half(Some(&p.plain)), in_half(p.native.as_ref()), dual),
                name,
                file,
                vars,
                var_names,
            });
        }
    }
    out
}

/// The procedures whose body reads a global or Interface variable (lower case).
fn readers_of(h: &program::Half, var: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (f, at, t) in h.references() {
        if matches!(t, Target::Global(g) if g.eq_ignore_ascii_case(var))
            && let Some(p) = h.proc_at(f, at)
            && !out.contains(&p.name)
        {
            out.push(p.name.clone());
        }
    }
    out
}

/// The procedures that `set` a variable (lower case), in code order.
fn setters_of(h: &program::Half, var: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (fi, f) in h.files.iter().enumerate() {
        for node in f.root.descendants() {
            if node.kind() != logos_syntax::SyntaxKind::STATEMENT {
                continue;
            }
            let toks: Vec<_> = node
                .children_with_tokens()
                .filter_map(|e| e.into_token())
                .filter(|t| t.kind() == logos_syntax::SyntaxKind::IDENT)
                .collect();
            let Some(head) = toks.first() else { continue };
            if !head.text().eq_ignore_ascii_case("set") {
                continue;
            }
            // `set <variable> <value>`: the variable is the first child expression.
            let Some(target) = node.children().next() else {
                continue;
            };
            if program::code_text(&target).eq_ignore_ascii_case(var) {
                let at: usize = node.text_range().start().into();
                if let Some(p) = h.proc_at(fi, at)
                    && !out.contains(&p.name)
                {
                    out.push(p.name.clone());
                }
            }
        }
    }
    out
}

/// Whether `go`'s body calls `tick` exactly once, outside every block.
fn ticks_once_in_go(h: &program::Half) -> bool {
    let Some(go) = h.proc("go") else {
        return true;
    };
    let Some(body) = &go.body else { return false };
    let refs = &h.files[go.file].refs;
    let mut top = 0;
    let mut any = 0;
    for t in body
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
    {
        let at: usize = t.text_range().start().into();
        if matches!(refs.get(&at), Some(Target::Primitive(p)) if p == "tick" || p == "tick-advance")
        {
            any += 1;
            let nested = t
                .parent_ancestors()
                .take_while(|a| a.kind() != logos_syntax::SyntaxKind::BODY)
                .any(|a| {
                    matches!(
                        a.kind(),
                        logos_syntax::SyntaxKind::COMMAND_BLOCK
                            | logos_syntax::SyntaxKind::ANON_COMMAND
                    )
                });
            if !nested {
                top += 1;
            }
        }
    }
    top == 1 && any == 1
}

/// The procedures (lower case) that `ask` a set of agents (a breed's name, or a primitive
/// that reports an agentset), over both halves.
fn agentset_asks(p: &Program) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let language = logos_syntax::builtin::language();
    for h in p.halves() {
        for (fi, f) in h.files.iter().enumerate() {
            for node in f.root.descendants() {
                if node.kind() != logos_syntax::SyntaxKind::STATEMENT {
                    continue;
                }
                let Some(head) = node
                    .children_with_tokens()
                    .filter_map(|e| e.into_token())
                    .find(|t| t.kind() == logos_syntax::SyntaxKind::IDENT)
                else {
                    continue;
                };
                let at: usize = head.text_range().start().into();
                if !matches!(f.refs.get(&at), Some(Target::Primitive(x)) if x == "ask" || x == "ask-concurrent")
                {
                    continue;
                }
                let Some(mut arg) = node.children().next() else {
                    continue;
                };
                while arg.kind() == logos_syntax::SyntaxKind::PARENS {
                    match arg.children().next() {
                        Some(c) => arg = c,
                        None => break,
                    }
                }
                let Some(ah) = arg
                    .children_with_tokens()
                    .filter_map(|e| e.into_token())
                    .find(|t| t.kind() == logos_syntax::SyntaxKind::IDENT)
                else {
                    continue;
                };
                let set = match f.refs.get(&usize::from(ah.text_range().start())) {
                    Some(Target::BreedPrimitive { pattern, .. }) => pattern.contains("<breeds>"),
                    Some(Target::Primitive(x)) => language
                        .returns
                        .get(x.as_str())
                        .is_some_and(|r| r.name.ends_with("set")),
                    _ => false,
                };
                if set
                    && let Some(pr) = h.proc_at(fi, at)
                    && !out.contains(&pr.name)
                {
                    out.push(pr.name.clone());
                }
            }
        }
    }
    out
}

/// What the code reads, one line per file or read: "`data/x.csv` (with `csv:from-file`, in
/// `load`)", or a read whose file name is built while the model runs; and the names those
/// built ones can be, as far as the code says.
fn file_reads(p: &Program, folder: &[String]) -> (Vec<String>, Vec<String>) {
    let mut built: Vec<String> = Vec::new();
    // Each half's reads; a read only one half of a dual file has is marked.
    let mut per_half: Vec<Vec<String>> = Vec::new();
    for h in p.halves() {
        let mut out: Vec<String> = Vec::new();
        for (fi, f) in h.files.iter().enumerate() {
            for node in f.root.descendants() {
                if !matches!(
                    node.kind(),
                    logos_syntax::SyntaxKind::STATEMENT | logos_syntax::SyntaxKind::REPORTER_APP
                ) {
                    continue;
                }
                let Some(head) = node
                    .children_with_tokens()
                    .filter_map(|e| e.into_token())
                    .find(|t| t.kind() == logos_syntax::SyntaxKind::IDENT)
                else {
                    continue;
                };
                let at: usize = head.text_range().start().into();
                let Some(Target::Primitive(prim)) = f.refs.get(&at) else {
                    continue;
                };
                if !READS.contains(&prim.as_str()) {
                    continue;
                }
                let arg = node
                    .children()
                    .find(|c| usize::from(c.text_range().start()) > at);
                let proc = h.proc_at(fi, at);
                let where_ = proc
                    .map(|pr| format!(" in `{}`", pr.name))
                    .unwrap_or_default();
                let file = f
                    .name
                    .as_ref()
                    .map(|n| format!(" (`{n}`)"))
                    .unwrap_or_default();
                // `file-open` opens a file to read or to write: the primitives after it in the
                // same procedure tell which.
                let how = if prim == "file-open" {
                    let used = |names: &[&str]| {
                        proc.is_some_and(|pr| {
                            let span = pr.span();
                            f.refs.iter().any(|(a, t)| {
                                span.contains(a)
                                    && matches!(t, Target::Primitive(x) if names.contains(&x.as_str()))
                            })
                        })
                    };
                    let reads = used(&[
                        "file-read",
                        "file-read-line",
                        "file-read-characters",
                        "file-at-end?",
                    ]);
                    let writes = used(&["file-print", "file-write", "file-type", "file-show"]);
                    match (reads, writes) {
                        (true, false) => "read with `file-open`",
                        (false, true) => continue,
                        _ => "opened with `file-open` (to read or to write)",
                    }
                    .to_owned()
                } else {
                    format!("read with `{prim}`")
                };
                let line = match arg.as_ref().map(program::code_text) {
                    Some(t) if t.starts_with('"') && t.ends_with('"') && t.len() > 1 => {
                        format!("`{}`: {how}{where_}{file}", t.trim_matches('"'))
                    }
                    Some(t) => {
                        let names: Vec<String> = arg
                            .as_ref()
                            .map(|a| paths::names(h, fi, a))
                            .unwrap_or_default();
                        if !names.is_empty() && names.iter().all(|n| paths::is_known(n)) {
                            built.extend(names.iter().cloned());
                            built_line(&names, &t, &how, &where_, &file, folder)
                        } else {
                            format!(
                                "the file named by the value of `{}` when it runs: \
                                 {how}{where_}{file}",
                                program::short(&t, 60)
                            )
                        }
                    }
                    None => format!("a file: {how}{where_}{file}"),
                };
                if !out.contains(&line) {
                    out.push(line);
                }
            }
        }
        per_half.push(out);
    }
    let mut out: Vec<String> = Vec::new();
    let both = per_half.len() == 2;
    for (i, half) in per_half.iter().enumerate() {
        for line in half {
            let in_other = both && per_half[1 - i].contains(line);
            let marked = match (both, in_other, i) {
                (false, _, _) | (true, true, _) => line.clone(),
                (true, false, 0) => format!("{line} *(NetLogo only)*"),
                _ => format!("{line} *(native engine only)*"),
            };
            if !out.contains(&marked) && !(i == 1 && in_other) {
                out.push(marked);
            }
        }
    }
    built.sort();
    built.dedup();
    (out, built)
}

/// A read whose file name the code builds: the names it can be, and the folder's files among
/// them.
fn built_line(
    names: &[String],
    code: &str,
    how: &str,
    where_: &str,
    file: &str,
    folder: &[String],
) -> String {
    let shown: Vec<String> = names.iter().take(4).map(|n| format!("`{n}`")).collect();
    let more = names.len().saturating_sub(4);
    let mut line = format!(
        "{}{}: {how}{where_}{file} (the name is the value of `{}`; ‹ › marks what only a run \
         knows)",
        shown.join(" or "),
        if more > 0 {
            format!(" or {more} more")
        } else {
            String::new()
        },
        program::short(code, 60)
    );
    if names.iter().any(|n| n.contains('‹')) {
        let found: Vec<String> = folder
            .iter()
            .filter(|f| names.iter().any(|n| paths::matches(n, f)))
            .cloned()
            .collect();
        if !found.is_empty() {
            line.push_str(&format!(
                ". Files in the model's folder it can be: {}",
                some_codes(&found, 8)
            ));
        }
    }
    line
}

/// Every string literal in the code with the procedure it is in (or "" outside one).
fn string_literals(p: &Program) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for h in p.halves() {
        for (fi, f) in h.files.iter().enumerate() {
            for el in f.root.descendants_with_tokens() {
                let Some(t) = el.as_token() else { continue };
                if t.kind() != logos_syntax::SyntaxKind::STRING {
                    continue;
                }
                let at: usize = t.text_range().start().into();
                let proc = h
                    .proc_at(fi, at)
                    .map(|p| p.name.clone())
                    .unwrap_or_default();
                out.push((t.text().trim_matches('"').to_owned(), proc));
            }
        }
    }
    out
}

/// The schedule of some entries over both halves: one list when they agree, both when not.
fn schedules(
    p: &Program,
    entries: &[&schedule::Entry],
    interface_globals: &[String],
    display: &HashSet<String>,
) -> schedule::Listed {
    let plain = schedule::list(&p.plain, entries, interface_globals, display);
    let Some(native) = &p.native else {
        return plain;
    };
    let nat = schedule::list(native, entries, interface_globals, display);
    if nat.text == plain.text {
        return plain;
    }
    let mut procedures = plain.procedures.clone();
    for x in &nat.procedures {
        if !procedures.contains(x) {
            procedures.push(x.clone());
        }
    }
    let mut problems = plain.problems.clone();
    problems.extend(nat.problems.clone());
    let a: Vec<&str> = plain.text.lines().collect();
    let b: Vec<&str> = nat.text.lines().collect();
    let mut text = String::from(
        "The two halves of the code differ here: a step only NetLogo runs (the plain half) is \
         marked *(NetLogo only)*, and one only Logos's native engine runs (the native half) is \
         marked *(native engine only)*.\n\n",
    );
    text.push_str(&merge_lines(&a, &b).join("\n"));
    schedule::Listed {
        text,
        procedures,
        problems,
    }
}

/// One line of a schedule list, with the lines nested under it.
struct Node {
    line: String,
    children: Vec<Node>,
}

/// A schedule list's lines as trees: a heading (a line that isn't a list item) holds the items
/// after it, and an item holds the items indented under it.
fn tree_of(lines: &[&str]) -> Vec<Node> {
    fn level(l: &str) -> usize {
        let t = l.trim_start();
        if t.starts_with("- ") {
            (l.len() - t.len()) / 2 + 1
        } else {
            0
        }
    }
    fn take(lines: &[&str], at: &mut usize, lvl: usize) -> Vec<Node> {
        let mut out = Vec::new();
        while *at < lines.len() {
            let l = lines[*at];
            if l.trim().is_empty() {
                *at += 1;
                continue;
            }
            if level(l) != lvl {
                break;
            }
            *at += 1;
            let children = take(lines, at, lvl + 1);
            out.push(Node {
                line: l.to_owned(),
                children,
            });
        }
        out
    }
    let mut at = 0;
    let mut out = Vec::new();
    while at < lines.len() {
        let before = at;
        out.extend(take(lines, &mut at, 0));
        // List items with no heading above them.
        out.extend(take(lines, &mut at, 1));
        if at == before {
            at += 1;
        }
    }
    out
}

/// A line's step without its notes, the reporters it uses, and its other notes.
fn split_notes(s: &str) -> (String, String, String) {
    const NOTES: [&str; 5] = [
        " (uses the reporter",
        " (its steps are listed above)",
        " (it is called again from within itself)",
        " (this list doesn't go deeper)",
        " calls)",
    ];
    let cut = NOTES
        .iter()
        .filter_map(|n| s.find(n))
        .map(|k| {
            // "(2 calls)": cut at its opening parenthesis.
            if s[k..].starts_with(" calls") {
                s[..k].rfind(" (").unwrap_or(k)
            } else {
                k
            }
        })
        .min();
    let Some(k) = cut else {
        return (s.to_owned(), String::new(), String::new());
    };
    let (base, notes) = (&s[..k], &s[k..]);
    match notes.strip_prefix(" (uses the reporter") {
        Some(r) => {
            let close = r.find(')').map_or(r.len(), |c| c + 1);
            (
                base.to_owned(),
                format!(" (uses the reporter{}", &r[..close]),
                r[close..].to_owned(),
            )
        }
        None => (base.to_owned(), String::new(), notes.to_owned()),
    }
}

/// Two halves' schedule lists as one: the steps both run once, in order, level by level (a
/// longest common subsequence of each level's steps); a step only one half runs is marked, with
/// the steps under it. A step both run whose notes differ says what each half's notes are.
fn merge_lines(a: &[&str], b: &[&str]) -> Vec<String> {
    fn render(n: &Node, mark: &str, out: &mut Vec<String>) {
        let t = n.line.trim_start();
        if !t.starts_with("- ") && !out.is_empty() {
            out.push(String::new());
        }
        out.push(format!("{}{mark}", n.line));
        for c in &n.children {
            render(c, "", out);
        }
    }
    fn merge(a: &[Node], b: &[Node], out: &mut Vec<String>) {
        let key = |n: &Node| split_notes(&n.line).0;
        let (n, m) = (a.len(), b.len());
        let mut l = vec![vec![0u32; m + 1]; n + 1];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                l[i][j] = if key(&a[i]) == key(&b[j]) {
                    l[i + 1][j + 1] + 1
                } else {
                    l[i + 1][j].max(l[i][j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < n || j < m {
            if i < n && j < m && key(&a[i]) == key(&b[j]) {
                let line = if a[i].line == b[j].line {
                    a[i].line.clone()
                } else {
                    let (base, pu, rest) = split_notes(&a[i].line);
                    let (_, nu, _) = split_notes(&b[j].line);
                    let strip = |u: &str| {
                        u.trim()
                            .trim_start_matches('(')
                            .trim_end_matches(')')
                            .to_owned()
                    };
                    let note = match (pu.is_empty(), nu.is_empty()) {
                        _ if pu == nu => pu.clone(),
                        (true, true) => String::new(),
                        (false, true) => format!(" (in NetLogo it {})", strip(&pu)),
                        (true, false) => format!(" (in the native engine it {})", strip(&nu)),
                        (false, false) => format!(
                            " (in NetLogo it {}; in the native engine it {})",
                            strip(&pu),
                            strip(&nu)
                        ),
                    };
                    format!("{base}{note}{rest}")
                };
                if !line.trim_start().starts_with("- ") && !out.is_empty() {
                    out.push(String::new());
                }
                out.push(line);
                merge(&a[i].children, &b[j].children, out);
                i += 1;
                j += 1;
            } else if i < n && (j == m || l[i + 1][j] >= l[i][j + 1]) {
                render(&a[i], " *(NetLogo only)*", out);
                i += 1;
            } else {
                render(&b[j], " *(native engine only)*", out);
                j += 1;
            }
        }
    }
    let mut out = Vec::new();
    merge(&tree_of(a), &tree_of(b), &mut out);
    out
}

/// The experiments the app passed, and those in the model's file it didn't name, with their
/// metrics.
fn all_experiments(model: &Nlogox, given: &[(String, Vec<String>)]) -> Vec<(String, Vec<String>)> {
    let mut out = given.to_vec();
    for e in model.experiment_elements() {
        let name = model.attribute_value(e, "name").unwrap_or_default();
        if out.iter().any(|(n, _)| *n == name) {
            continue;
        }
        let metrics: Vec<String> = e
            .child("metrics")
            .map(|m| {
                m.elements()
                    .filter(|x| x.name == "metric")
                    .filter_map(|x| model.element_text(x).ok())
                    .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
                    .filter(|t| !t.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        out.push((name, metrics));
    }
    out
}

/// What the experiments record, one sentence for those that record the same.
fn observed_by(experiments: &[(String, Vec<String>)]) -> Vec<String> {
    let mut groups: Vec<(&[String], Vec<String>)> = Vec::new();
    for (name, metrics) in experiments {
        if metrics.is_empty() {
            continue;
        }
        match groups.iter_mut().find(|(m, _)| *m == metrics.as_slice()) {
            Some((_, names)) => names.push(name.clone()),
            None => groups.push((metrics, vec![name.clone()])),
        }
    }
    groups
        .iter()
        .map(|(metrics, names)| {
            let shown: Vec<String> = metrics.iter().map(|m| program::short(m, 80)).collect();
            format!(
                "Experiment{} {} record{} {}",
                if names.len() == 1 { "" } else { "s" },
                codes(names),
                if names.len() == 1 { "s" } else { "" },
                codes(&shown)
            )
        })
        .collect()
}

/// A line for each experiment's repetitions, varied values and seed, one for those alike.
fn experiment_settings(model: &Nlogox) -> Vec<String> {
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for (i, e) in model.experiment_elements().iter().enumerate() {
        let name = model.attribute_value(e, "name").unwrap_or_default();
        let repetitions = model
            .attribute_value(e, "repetitions")
            .and_then(|r| r.trim().parse::<u64>().ok())
            .unwrap_or(1);
        let mut parts = vec![format!(
            "{repetitions} repetition{} of each combination of values",
            if repetitions == 1 { "" } else { "s" }
        )];
        let mut fixed = 0;
        for set in model.experiment_value_sets(i) {
            match set {
                ValueSet::Enumerated { variable, values } if values.len() > 1 => {
                    let shown: Vec<String> = values.iter().take(12).cloned().collect();
                    let more = values.len() - shown.len();
                    parts.push(format!(
                        "varies `{variable}` over {}{}",
                        codes(&shown),
                        if more > 0 {
                            format!(" and {more} more")
                        } else {
                            String::new()
                        }
                    ));
                }
                ValueSet::Enumerated { .. } => fixed += 1,
                ValueSet::Stepped {
                    variable,
                    first,
                    step,
                    last,
                } => parts.push(format!(
                    "varies `{variable}` from {first} to {last} in steps of {step}"
                )),
            }
        }
        if fixed > 0 {
            parts.push(format!(
                "holds {fixed} other input{} at one value",
                if fixed == 1 { "" } else { "s" }
            ));
        }
        for tag in ["setup", "go"] {
            let code = e
                .child(tag)
                .and_then(|c| model.element_text(c).ok())
                .unwrap_or_default();
            if words(&code).contains("random-seed") {
                parts.push(format!(
                    "sets the random seed in its {tag} commands (`{}`)",
                    program::short(&code.split_whitespace().collect::<Vec<_>>().join(" "), 70)
                ));
            }
        }
        let line = parts.join("; ");
        match groups.iter_mut().find(|(l, _)| *l == line) {
            Some((_, names)) => names.push(name),
            None => groups.push((line, vec![name])),
        }
    }
    groups
        .iter()
        .map(|(line, names)| format!("- {}: {line}.", codes(names)))
        .collect()
}

/// Code Logos couldn't parse: "line 12 of `x.nls`: message".
fn parse_problems(p: &Program, a: &schedule::Listed, b: &schedule::Listed) -> Vec<String> {
    let mut out = Vec::new();
    for h in p.halves() {
        for f in &h.files {
            if let Some(e) = f.errors.first() {
                let s = format!(
                    "line {} of {}: {}",
                    f.line_of(e.span.start),
                    f.label()
                        .replace("the model's code", "the model's code section"),
                    e.message
                );
                if !out.contains(&s) {
                    out.push(s);
                }
            }
        }
    }
    for (head, err) in a.problems.iter().chain(&b.problems) {
        let s = format!("{}: {err}", head.replace("**", ""));
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

/// What the code's native blocks mean for the draft.
fn dual_note(p: &Program) -> String {
    let mut s = String::from(
        "> The code has native blocks (`@logos:native`): Logos's native engine runs their native \
         lines and NetLogo runs their plain lines. Where the two halves differ, this draft says \
         which half it describes.",
    );
    if !p.unused_blocks.is_empty() {
        s.push_str(&format!(
            " {} block{} can't be used by the native engine, which runs {} plain lines instead: {}.",
            p.unused_blocks.len(),
            if p.unused_blocks.len() == 1 { "" } else { "s" },
            if p.unused_blocks.len() == 1 { "its" } else { "their" },
            p.unused_blocks
                .iter()
                .map(|(f, l, why)| format!("line {l} of {f} ({why})"))
                .collect::<Vec<_>>()
                .join("; ")
        ));
    }
    s.push_str("\n\n");
    s
}

#[cfg(test)]
mod tests;
