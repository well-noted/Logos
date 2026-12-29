//! Export to NetLogo (`model.export_nlogox`, `logos export`, the app's Export to NetLogo...) and
//! adding continuous time to a model (Model > Add continuous time).
//!
//! The export is a list of files: the `.nlogox` and the files the model needs beside it, with a
//! report of what was done with each Logos-only feature. The feature table
//! ([`crate::features`]) says what that is: continuous time is translated to NetLogo code,
//! included `.nls` files and the LLM bridge's files are written beside the model, the diagram
//! and the Logos settings travel in the Logos block at the end of the code (
//! [`logos_project::carry`]), and code NetLogo can't run is disabled in marked comments. Opening
//! the export in Logos restores it all ([`logos_project::carry::plan_import`]).

use std::path::{Component, Path, PathBuf};

use logos_engine_native::prims::time::{SHIM, SHIM_FILE, is_shim};
use logos_nlogox::Nlogox;
use logos_project::carry::{Block, CarriedFile, with_block};
use logos_project::{PROJECT_FILE, Project};
use schemars::JsonSchema;
use serde::Serialize;

use crate::CallError;
use crate::behavior::add_nls_include;
use crate::features::{self, ExportRule, Feature, disable, table};

/// What the export did to the model, so the person knows what NetLogo will and will not run.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExportReport {
    /// Features NetLogo can't run, whose code is held in `@logos:disabled` comments with a
    /// stand-in NetLogo runs; opening the export in Logos puts it back.
    pub disabled_features: Vec<String>,
    /// Native-only features replaced by NetLogo code: continuous time (events and state
    /// interrupts), through the `logos-time.nls` given in `files`.
    pub translated_features: Vec<String>,
    /// Features carried as they are: as files beside the model, as comments NetLogo ignores, or
    /// in the Logos block at the end of the code.
    #[serde(default)]
    pub carried_features: Vec<String>,
    /// The ids of the Logos features the model uses (the feature table's rows), which the
    /// Logos block lists too.
    #[serde(default)]
    pub features: Vec<String>,
    /// Whether NetLogo compiled the export: "not compiled" when it wasn't tried.
    #[serde(default)]
    pub compile: String,
    /// The errors NetLogo found when it compiled the export.
    #[serde(default)]
    pub compile_errors: Vec<String>,
    /// One sentence for the person.
    pub summary: String,
}

/// What the report says when the export wasn't compiled in NetLogo.
pub const NOT_COMPILED: &str = "not compiled";

/// A file the exported model needs in its folder.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExportedFile {
    /// The file's name as the model's `__includes` gives it, relative to the `.nlogox`.
    pub name: String,
    pub text: String,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Exported {
    /// The model as a `.nlogox` file NetLogo 7 opens.
    pub nlogox: String,
    /// The files to save next to it, such as `logos-time.nls`.
    pub files: Vec<ExportedFile>,
    /// The model's data files and notices (`data/...`, `ATTRIBUTION.md`, `PROVENANCE.md`), relative to its folder: copied as
    /// they are beside the export when it is written to another folder. `logos.toml` is not here: it travels in the block.
    #[serde(default)]
    pub copies: Vec<String>,
    /// The folder the model is in, where `copies` are read.
    #[serde(skip)]
    pub source_dir: PathBuf,
    pub report: ExportReport,
}

/// The `llm:` primitives Logos adds to NetLogo's LLM extension (`docs/llm-embeddings.md`).
const EMBEDDING_PRIMITIVES: [&str; 5] = [
    "llm:embed",
    "llm:embed-all",
    "llm:set-embedding-model",
    "llm:cosine",
    "llm:nearest",
];

fn inside(name: &str) -> bool {
    let p = Path::new(name);
    !p.is_absolute()
        && p.components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

/// The features `code` (and the files beside the model) use, in table order.
struct Uses {
    ids: Vec<&'static str>,
}

impl Uses {
    fn add(&mut self, id: &'static str) {
        if !self.ids.contains(&id) {
            self.ids.push(id);
        }
    }
}

/// The text of a file beside the model, for the block or the files. Every file that leaves in
/// an export comes through here, so it passes the writer guard (`logos_nlogox::outbound`): an
/// instructor's answer keys are taken out of the settings, and a file that cannot be cleared
/// is not carried (fail closed).
fn beside(read: &dyn Fn(&Path) -> Option<String>, dir: &Path, name: &str) -> Option<String> {
    let text = read(&dir.join(name))?;
    logos_nlogox::outbound::scrub_text(name, &text).ok()
}

/// Exports the model at `path`; `read` gives the text of a file (the open buffer, or the file on
/// disk).
pub fn export_nlogox(
    path: &Path,
    read: &dyn Fn(&Path) -> Option<String>,
) -> Result<Exported, CallError> {
    export_to(features::Target::NetLogo, path, read)
}

/// Exports the model at `path` for `target`.
pub fn export_to(
    target: features::Target,
    path: &Path,
    read: &dyn Fn(&Path) -> Option<String>,
) -> Result<Exported, CallError> {
    let shown = path.to_string_lossy().replace('\\', "/");
    let text = read(path).ok_or_else(|| CallError::not_found(format!("cannot read {shown}")))?;
    let mut model = Nlogox::parse(text).map_err(|e| {
        CallError::failed(format!(
            "{shown} is not a model file NetLogo 7 can read: {e}"
        ))
    })?;
    let code = model.code().unwrap_or_default();
    // A bare file name's parent is empty, which names no folder to `canonicalize` or `read_dir`.
    let dir = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let model_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem = path
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut uses = Uses { ids: Vec::new() };
    let mut files: Vec<ExportedFile> = Vec::new();
    let mut translated_features = Vec::new();
    let mut carried_features = Vec::new();
    let mut disabled_features = Vec::new();
    let mut carried: Vec<CarriedFile> = Vec::new();
    let structure = logos_syntax::structure_of([code.as_str()]);

    // Code that disables features NetLogo can't run, in the model and in its included files.
    let disabling: Vec<&Feature> = table(target)
        .iter()
        .filter(|f| f.export == ExportRule::Disable)
        .collect();
    // Two cases the export can't make into a model NetLogo opens without losing something, so it
    // says so and writes nothing.
    for f in &disabling {
        let sliders = crate::interface::sliders_naming(&model, f);
        if !sliders.is_empty() {
            return Err(CallError::failed(format!(
                "{shown} can't be exported for NetLogo: {} name a primitive of the {} extension, \
                 which NetLogo 7.0.4 doesn't ship, and NetLogo evaluates a slider's bounds when \
                 it opens the model. A slider's bound can't be set from a procedure, so give \
                 those sliders plain numbers, or a global variable that `setup` sets instead, \
                 and export again.",
                sliders.join(", "),
                f.extensions.join(", ")
            )));
        }
    }
    // An export that hasn't been opened in Logos holds the originals of its interface stand-ins
    // only in its Logos block, and this export would replace that block. (The originals of
    // disabled code stay where they are, in comments, so code alone is no reason to refuse.)
    match logos_project::carry::read_block(&code) {
        logos_project::carry::BlockRead::Intact(b) if !b.widgets.is_empty() => {
            return Err(CallError::failed(format!(
                "{shown} is itself an export that hasn't been opened in Logos yet: its \
                 interface holds stand-ins for fields NetLogo can't run, with the originals \
                 kept in its Logos block. Exporting it again would replace that block and lose \
                 the originals. Open it in Logos first (that puts the originals back), then \
                 export."
            )));
        }
        // A block that can't be read (edited since, or written by a newer Logos) is replaced
        // too, and may have held originals: say so, rather than lose them without a word.
        logos_project::carry::BlockRead::SetAside(why) => carried_features.push(format!(
            "The model's old Logos block was not carried: {why}, so it is replaced by this \
             export's block, and anything it held (interface fields' originals, files) is not \
             in the export."
        )),
        _ => {}
    }
    let disable_all = |text: &str, place: &str, uses: &mut Uses, notes: &mut Vec<String>| {
        let mut text = text.to_owned();
        for f in &disabling {
            let (out, names) = disable(&text, f);
            if names.is_empty() {
                continue;
            }
            uses.add(f.id);
            notes.push(format!(
                "In {place}: {}, which use the {} extension (NetLogo 7.0.4 doesn't ship it), are \
                 held in comments with stand-ins that stop with a message; opening the export in \
                 Logos puts them back.",
                names.join(", "),
                f.extensions.join(", ")
            ));
            text = out;
        }
        text
    };

    // Split code: the markers are comments, which NetLogo keeps.
    if logos_project::split::is_split(&code) {
        uses.add("split-sections");
        carried_features.push(
            "Split code: the section markers are comments NetLogo keeps, so the sections come \
             back when the model is opened in Logos."
                .to_owned(),
        );
    }
    if code.lines().any(|l| {
        l.trim_start()
            .trim_start_matches(';')
            .trim_start()
            .starts_with("@view-overlay")
            || l.trim_start()
                .trim_start_matches(';')
                .trim_start()
                .starts_with("@logos:overlay")
    }) {
        uses.add("view-overlays");
        carried_features.push(
            "View overlays: their declarations are comments, which NetLogo ignores and keeps."
                .to_owned(),
        );
    }

    // Native blocks: the model's live code is plain NetLogo, which NetLogo
    // runs; Logos's native versions are held in comments NetLogo ignores and keeps.
    let mut native_blocks = !logos_syntax::native::view(&code).blocks.is_empty();

    if logos_project::background::parse(&code).is_some() {
        uses.add("interface-background");
        carried_features.push(
            "Interface background: NetLogo has no such setting and ignores it, so its Interface \
             tab keeps NetLogo's own background. The choice is a comment in the code, which \
             NetLogo keeps, so it comes back when the model is opened in Logos."
                .to_owned(),
        );
    }

    if !logos_nlogox::labels::parse(&code).is_empty() {
        uses.add("widget-labels");
        carried_features.push(
            "Widget labels: a slider's or chooser's own label is a comment in the code, which \
             NetLogo keeps and ignores, so NetLogo shows the variable's name. The label comes \
             back when the model is opened in Logos."
                .to_owned(),
        );
    }

    if !logos_nlogox::colors::parse(&code).is_empty() {
        uses.add("widget-colors");
        carried_features.push(
            "Widget colors: a slider's, switch's, chooser's or input box's own color is a \
             `; @widget-color` comment in the code, which NetLogo keeps and ignores, so NetLogo \
             draws the widget in its own colors. The color comes back when the model is opened in \
             Logos."
                .to_owned(),
        );
    }

    // Every included file is written beside the export, with the bridge's module and settings.
    let mut named = Vec::new();
    for include in &structure.includes {
        let file_name = Path::new(include)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if file_name == SHIM_FILE {
            // Continuous time: the model includes `logos-time.nls`, whose procedures are
            // NetLogo code, so NetLogo needs only the file. The model's own copy is given if it
            // has one; the native engine runs its queue only for the file as Logos writes it.
            let (text, sentence) = match read(&dir.join(include)) {
                Some(own) if !is_shim(&own) => (
                    own,
                    "Continuous time (events and state interrupts) runs through the model's \
                     own logos-time.nls, which differs from the one Logos writes; it is given \
                     as it is, and both engines run it as the NetLogo code it is.",
                ),
                _ => (
                    SHIM.to_owned(),
                    "Continuous time (events and state interrupts) runs through logos-time.nls, \
                     given with the model, which gives the same results as the native engine.",
                ),
            };
            uses.add("continuous-time");
            translated_features.push(sentence.to_owned());
            files.push(ExportedFile {
                name: include.clone(),
                text,
            });
            continue;
        }
        if !inside(include) {
            carried_features.push(format!(
                "{include} is outside the model's folder, so it is not written beside the \
                 export; NetLogo finds it only from a folder where that path leads to it."
            ));
            continue;
        }
        let Some(text) = read(&dir.join(include)) else {
            carried_features.push(format!(
                "{include} is in __includes but wasn't found, so it is not written; NetLogo \
                 will report it missing."
            ));
            continue;
        };
        let id = match file_name.as_str() {
            crate::behavior::NLS_FILE | crate::behavior::LEGACY_NLS_FILE => "behavior-library",
            crate::ecology::NLS_FILE | crate::ecology::LEGACY_NLS_FILE => "ecology-library",
            logos_llm::bridge::NLS_FILE => "llm-bridge",
            _ => "included-code",
        };
        uses.add(id);
        native_blocks |= !logos_syntax::native::view(&text).blocks.is_empty();
        let text = disable_all(&text, include, &mut uses, &mut disabled_features);
        files.push(ExportedFile {
            name: include.clone(),
            text,
        });
        named.push(include.clone());
        if id == "llm-bridge" {
            for extra in [
                logos_llm::bridge::MODULE_FILE,
                logos_llm::bridge::SETTINGS_FILE,
            ] {
                match beside(read, dir, extra) {
                    Some(text) => {
                        files.push(ExportedFile {
                            name: extra.to_owned(),
                            text,
                        });
                        named.push(extra.to_owned());
                    }
                    None => carried_features.push(format!(
                        "The LLM bridge's {extra} wasn't found beside the model, so it is not \
                         written; the bridge needs it in NetLogo."
                    )),
                }
            }
        }
    }
    if native_blocks {
        uses.add("native-fallback");
        carried_features.push(
            "Native blocks: where Logos's native engine has its own version of some code (the landscape or multiplex extensions, which NetLogo doesn't have), the model's live code is plain NetLogo, which NetLogo runs, and the native version is held in comments NetLogo ignores and keeps. Logos runs the native version, and uses the plain one for a block edited since it was written."
                .to_owned(),
        );
    }
    if !named.is_empty() {
        carried_features.push(format!(
            "Written beside the model, as NetLogo runs them: {}.",
            named.join(", ")
        ));
    }

    // Files NetLogo has no place for travel in the Logos block.
    let project_text = beside(read, dir, PROJECT_FILE);
    let project = project_text
        .as_deref()
        .and_then(|t| Project::parse(dir, t).ok())
        .filter(|p| p.model().is_ok_and(|m| m == model_name));
    // A landscape model's `logos.toml` has no `[project]` table; it still travels.
    let plain_project = project.is_none()
        && project_text.as_deref().is_some_and(|t| {
            t.parse::<toml_edit::DocumentMut>()
                .is_ok_and(|d| d.get("project").is_none())
        });
    let mut to_block = |id: &'static str, name: String, text: String| {
        if carried.iter().all(|c: &CarriedFile| c.name != name) {
            uses.add(id);
            carried.push(CarriedFile { name, text });
        }
    };
    if let (Some(text), true) = (&project_text, project.is_some() || plain_project) {
        to_block("project-settings", PROJECT_FILE.to_owned(), text.clone());
    }
    for chart in logos_project::flow::charts::list(path) {
        if let Some(text) = beside(read, dir, &chart.file) {
            to_block("diagram", chart.file, text);
        }
    }
    let experiments = format!("{stem}.experiments.toml");
    // Features the settings file holds besides designs, added once the block is made.
    let mut in_settings: Vec<&'static str> = Vec::new();
    if let Some(text) = beside(read, dir, &experiments) {
        let doc = text.parse::<toml_edit::DocumentMut>().ok();
        let notes = doc.as_ref().is_some_and(|d| {
            d.get("experiments")
                .and_then(toml_edit::Item::as_table_like)
                .is_some_and(|t| t.iter().any(|(_, e)| e.get("notes").is_some()))
        });
        let presets = doc.as_ref().is_some_and(|d| {
            d.get("presets")
                .and_then(toml_edit::Item::as_table_like)
                .is_some_and(|t| !t.is_empty())
        });
        to_block("experiment-designs", experiments, text);
        if notes {
            in_settings.push("experiment-notes");
        }
        if presets {
            in_settings.push("experiment-presets");
        }
    }
    for (id, name) in [
        ("behavior-settings", crate::behavior::SETTINGS_FILE),
        ("behavior-settings", crate::behavior::LEGACY_SETTINGS_FILE),
        ("ecology-settings", crate::ecology::SETTINGS_FILE),
        ("ecology-settings", crate::ecology::LEGACY_SETTINGS_FILE),
        ("assignment", logos_experiment::assignment::ASSIGNMENT_FILE),
    ] {
        if let Some(text) = beside(read, dir, name) {
            to_block(id, name.to_owned(), text);
        }
    }
    if let Some(p) = &project {
        for f in p.files().unwrap_or_default() {
            let Some(dict) = f.dictionary.filter(|d| inside(d)) else {
                continue;
            };
            if let Some(text) = beside(read, dir, &dict) {
                to_block("data-dictionaries", dict, text);
            }
        }
    }
    // The ODD kept as data.
    #[cfg(feature = "llm-and-publishing")]
    {
        let odd = logos_project::odd::file_for(Path::new(&model_name));
        let odd = odd.to_string_lossy().into_owned();
        if let Some(text) = beside(read, dir, &odd) {
            to_block("odd", odd, text);
        }
    }
    for id in in_settings {
        uses.add(id);
    }
    if !carried.is_empty() {
        let names: Vec<&str> = carried.iter().map(|c| c.name.as_str()).collect();
        carried_features.push(format!(
            "In the Logos block at the end of the code, which NetLogo ignores and Logos \
             restores: {}.",
            names.join(", ")
        ));
    }

    let mut out_code = disable_all(&code, "the model's code", &mut uses, &mut disabled_features);
    // The interface and the experiments: a monitor or a pen that names the extension's
    // primitives would stop NetLogo opening the model, so each is replaced by a stand-in and the
    // original goes in the Logos block.
    let mut disabled_widgets = Vec::new();
    for f in &disabling {
        let found = crate::interface::disable(&mut model, f).map_err(CallError::failed)?;
        if found.is_empty() {
            continue;
        }
        uses.add(f.id);
        disabled_features.push(format!(
            "In the interface and the experiments: {}, which use the {} extension (NetLogo 7.0.4 doesn't ship it), are replaced by stand-ins NetLogo can run; opening the export in Logos puts them back.",
            found
                .iter()
                .map(|w| w.what.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            f.extensions.join(", ")
        ));
        disabled_widgets.extend(found);
    }
    // Extensions NetLogo's library offers are kept, with what NetLogo needs to run them.
    let mut required = false;
    for f in table(target)
        .iter()
        .filter(|f| f.export == ExportRule::Require)
    {
        let used: Vec<&str> = f
            .extensions
            .iter()
            .copied()
            .filter(|e| {
                structure
                    .extensions
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(e))
            })
            .collect();
        if used.is_empty() {
            continue;
        }
        uses.add(f.id);
        required = true;
        carried_features.push(format!(
            "The model uses the {} extension, which NetLogo 7.0.4 doesn't ship. Its code is \
             exported as it is; NetLogo runs it once it has {}.",
            used.join(", "),
            f.needs
        ));
        // Logos's embedding primitives are not in NetLogo's extension, so installing it does
        // not make them run (docs/llm-embeddings.md).
        if f.id == "llm-extension" {
            let lower = code.to_ascii_lowercase();
            let mine: Vec<&str> = EMBEDDING_PRIMITIVES
                .iter()
                .copied()
                .filter(|p| {
                    lower.match_indices(*p).any(|(i, m)| {
                        !lower[i + m.len()..]
                            .starts_with(|c: char| c.is_ascii_alphanumeric() || c == '-')
                    })
                })
                .collect();
            if !mine.is_empty() {
                carried_features.push(format!(
                    "The model uses {}, which are Logos's own additions to the llm extension:                      NetLogo's extension has no embeddings, so NetLogo will not compile them.                      The LLM bridge (llm-embed, llm-cosine and llm-nearest in logos-llm.nls)                      does the same in NetLogo.",
                    mine.join(", ")
                ));
            }
        }
    }
    // The manifest lists what the model uses in the table's order.
    let features: Vec<String> = table(target)
        .iter()
        .filter(|f| uses.ids.contains(&f.id))
        .map(|f| f.id.to_owned())
        .collect();
    if !features.is_empty() {
        out_code = with_block(
            &out_code,
            &Block {
                model: model_name.clone(),
                features: features.clone(),
                files: carried,
                widgets: disabled_widgets,
                separator: String::new(),
            },
        );
    }
    if out_code != code {
        model
            .set_code(&out_code)
            .map_err(|e| CallError::failed(format!("cannot write the exported code: {e}")))?;
    }
    let summary = if features.is_empty() {
        "The model uses no native-only features, so it is exported as it is and NetLogo runs \
         all of it."
    } else if required && disabled_features.is_empty() {
        "The model is exported with the files it needs next to it; NetLogo runs all of it once \
         it has the extensions named below, and its Logos features come back when it is opened \
         in Logos."
    } else if !disabled_features.is_empty() {
        "The model is exported with the files it needs next to it; NetLogo runs all of it but \
         the disabled parts, which come back when it is opened in Logos."
    } else {
        "The model is exported with the files it needs next to it; NetLogo runs all of it, and \
         its Logos features come back when it is opened in Logos."
    };
    // The data folder and notices go as they are (bytes), not through the block.
    let companions = logos_nlogox::companions::of(dir);
    let copies: Vec<String> = companions
        .files
        .into_iter()
        .filter(|f| f != PROJECT_FILE)
        .collect();
    if !copies.is_empty() {
        let bytes: u64 = copies
            .iter()
            .filter_map(|f| std::fs::metadata(dir.join(f)).ok())
            .map(|m| m.len())
            .sum();
        carried_features.push(format!(
            "The model's data and notices ({} files, {:.1} MB: data/, ATTRIBUTION.md, PROVENANCE.md) are copied beside the export when it is saved to another folder.",
            copies.len(),
            bytes as f64 / 1_048_576.0
        ));
    }
    if !companions.skipped.is_empty() {
        carried_features.push(format!(
            "Left out, because a link can't be copied: {}.",
            companions.skipped.join(", ")
        ));
    }
    Ok(Exported {
        nlogox: model.into_text(),
        files,
        copies,
        source_dir: dir.to_path_buf(),
        report: ExportReport {
            disabled_features,
            translated_features,
            carried_features,
            features,
            compile: NOT_COMPILED.to_owned(),
            compile_errors: Vec::new(),
            summary: summary.into(),
        },
    })
}

/// The line (from 1) of a NetLogo error's start, which NetLogo gives in UTF-16 units.
fn line_at(code: &str, utf16: usize) -> usize {
    let mut units = 0;
    let mut line = 1;
    for c in code.chars() {
        if units >= utf16 {
            break;
        }
        if c == '\n' {
            line += 1;
        }
        units += c.len_utf16();
    }
    line
}

/// Compiles the export in NetLogo: writes its files into a new folder of their own, has
/// `open` open the model there (NetLogo, through the bridge; it closes the workspace again),
/// records what NetLogo said in the report, and removes the folder. `netlogo` names NetLogo in
/// the report ("NetLogo 7.0.4"); `open` gives NetLogo's answer or why it couldn't be asked.
pub fn compile_in_netlogo(
    exported: &mut Exported,
    netlogo: &str,
    open: &dyn Fn(&Path) -> Result<logos_protocol::OpenResult, String>,
) {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir =
        std::env::temp_dir().join(format!("logos-export-check-{}-{stamp}", std::process::id()));
    let model = dir.join("export.nlogox");
    let result = write_export(exported, &model, true).and_then(|_| open(&model));
    let _ = std::fs::remove_dir_all(&dir);
    let code = Nlogox::parse(exported.nlogox.clone())
        .ok()
        .and_then(|m| m.code().ok())
        .unwrap_or_default();
    let report = &mut exported.report;
    report.compile_errors.clear();
    match result {
        Err(e) => report.compile = format!("{NOT_COMPILED}: {e}"),
        Ok(r) if r.compiled => report.compile = format!("compiles in {netlogo}"),
        Ok(r) => {
            report.compile = format!("{netlogo} found errors");
            report.compile_errors = r
                .errors
                .iter()
                .map(|e| match &e.span.file {
                    Some(f) if !f.is_empty() => format!("{f}: {}", e.message),
                    _ => format!(
                        "line {}: {}",
                        line_at(&code, e.span.start as usize),
                        e.message
                    ),
                })
                .collect();
        }
    }
}

/// A file the export would write and what is there now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub path: PathBuf,
    /// True if the file exists with other content than the export's.
    pub conflict: bool,
}

/// Where each file of the export goes when the model is written to `out`: the `.nlogox` first,
/// then the files beside it. A file name that leaves the folder is refused.
pub fn targets(exported: &Exported, out: &Path) -> Result<Vec<Target>, String> {
    let dir = out.parent().unwrap_or(Path::new(""));
    let mut all = vec![(out.to_path_buf(), exported.nlogox.as_str())];
    for f in &exported.files {
        if !inside(&f.name) {
            return Err(format!(
                "{} is outside the folder the model is exported to",
                f.name
            ));
        }
        all.push((dir.join(&f.name), f.text.as_str()));
    }
    let mut out_targets: Vec<Target> = all
        .into_iter()
        .map(|(path, text)| {
            let conflict = std::fs::read_to_string(&path).is_ok_and(|now| now != text)
                || (path.exists() && !path.is_file());
            Target { path, conflict }
        })
        .collect();
    // The data files and notices, when the export goes to another folder than the model's.
    if copies_wanted(exported, dir) {
        for rel in &exported.copies {
            if !inside(rel) {
                return Err(format!(
                    "{rel} is outside the folder the model is exported to"
                ));
            }
            let path = dir.join(rel);
            let conflict = path.exists()
                && (!path.is_file()
                    || std::fs::read(&path).ok()
                        != std::fs::read(exported.source_dir.join(rel)).ok());
            out_targets.push(Target { path, conflict });
        }
    }
    Ok(out_targets)
}

/// True when the export's copies are to be written: there are some and `dir` isn't the model's folder.
fn copies_wanted(exported: &Exported, dir: &Path) -> bool {
    if exported.copies.is_empty() || exported.source_dir.as_os_str().is_empty() {
        return false;
    }
    let (a, b) = (
        std::fs::canonicalize(&exported.source_dir),
        std::fs::canonicalize(if dir.as_os_str().is_empty() {
            Path::new(".")
        } else {
            dir
        }),
    );
    !matches!((a, b), (Ok(a), Ok(b)) if a == b)
}

/// Writes the model to `out` and its files beside it. Nothing is written if a file exists with
/// other content, unless `overwrite`. Returns the files written, the `.nlogox` first.
pub fn write_export(
    exported: &Exported,
    out: &Path,
    overwrite: bool,
) -> Result<Vec<PathBuf>, String> {
    let targets = targets(exported, out)?;
    let conflicts: Vec<String> = targets
        .iter()
        .filter(|t| t.conflict)
        .map(|t| t.path.display().to_string())
        .collect();
    if !overwrite && !conflicts.is_empty() {
        return Err(format!(
            "already exists with other content: {}",
            conflicts.join(", ")
        ));
    }
    let texts = std::iter::once(exported.nlogox.as_str())
        .chain(exported.files.iter().map(|f| f.text.as_str()));
    let mut written = Vec::new();
    for (t, text) in targets.iter().zip(texts) {
        if let Some(parent) = t.path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&t.path, text).map_err(|e| format!("{}: {e}", t.path.display()))?;
        written.push(t.path.clone());
    }
    // The files copied as they are (data, notices) follow the text files in `targets`.
    for (t, rel) in targets
        .iter()
        .skip(1 + exported.files.len())
        .zip(&exported.copies)
    {
        if let Some(parent) = t.path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        // By bytes, through the writer guard, so a settings file among them never carries answer keys.
        let bytes =
            std::fs::read(exported.source_dir.join(rel)).map_err(|e| format!("{rel}: {e}"))?;
        let bytes = logos_nlogox::outbound::scrub(rel, &bytes)?;
        std::fs::write(&t.path, bytes).map_err(|e| format!("{}: {e}", t.path.display()))?;
    }
    Ok(written)
}

/// The code with `logos-time.nls` in its `__includes`; unchanged if it is there already.
pub fn with_continuous_time(code: &str) -> String {
    add_nls_include(code, SHIM_FILE)
}

/// Writes `logos-time.nls` into the model's folder when it is not there. A file already there is
/// kept, as it may be the model's own copy. Returns whether a file was written.
pub fn write_time_file(dir: &Path) -> Result<bool, String> {
    let file = dir.join(SHIM_FILE);
    if file.exists() {
        return Ok(false);
    }
    std::fs::write(&file, SHIM).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn continuous_time_is_added_once() {
        let once = with_continuous_time("to go\nend\n");
        assert!(once.starts_with("__includes [ \"logos-time.nls\" ]"));
        assert_eq!(with_continuous_time(&once), once);
        let other = with_continuous_time("__includes [ \"a.nls\" ]\nto go\nend\n");
        assert!(other.contains("\"a.nls\" \"logos-time.nls\""), "{other}");
    }

    #[test]
    fn notes_and_presets_travel_in_the_block_and_are_listed() {
        let dir = Path::new("C:/m");
        let model = dir.join("Patch Choice.nlogox");
        let settings = "format = 1\n[experiments.sweep]\nworkers = 2\npreset = \"Part A\"\n\n\
                        [experiments.sweep.notes]\nhypothesis = \"more\"\n\n\
                        [presets.\"Part A\"]\nrepetitions = 4\n";
        let read = |p: &Path| {
            if p == model {
                Some(
                    "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" \
                     snapToGrid=\"true\">\n  <code><![CDATA[to go\nend\n]]></code>\n  <widgets>\n  \
                     </widgets>\n  <info></info>\n</model>\n"
                        .to_owned(),
                )
            } else if p == dir.join("Patch Choice.experiments.toml") {
                Some(settings.to_owned())
            } else if p == dir.join("assignment.toml") {
                Some("format = 1\ntitle = \"Patch choice\"\n".to_owned())
            } else {
                None
            }
        };
        let e = export_nlogox(&model, &read).unwrap();
        assert_eq!(
            e.report.features,
            [
                "experiment-designs",
                "experiment-notes",
                "experiment-presets",
                "assignment"
            ]
        );
        assert!(
            e.report.carried_features[0].contains("Patch Choice.experiments.toml"),
            "{:?}",
            e.report.carried_features
        );
        let plain = |p: &Path| {
            if p == dir.join("Patch Choice.experiments.toml") {
                Some("format = 1\n[experiments.sweep]\nworkers = 2\n".to_owned())
            } else if p == dir.join("assignment.toml") {
                None
            } else {
                read(p)
            }
        };
        let e = export_nlogox(&model, &plain).unwrap();
        assert_eq!(e.report.features, ["experiment-designs"]);
    }

    /// The export's Logos block carries the settings, never an answer key.
    #[test]
    fn a_presets_answer_keys_are_not_in_the_exported_block() {
        const CANARY: &str = "CANARY-2b8f40a6";
        let dir = Path::new("C:/m");
        let model = dir.join("Patch Choice.nlogox");
        let settings = format!(
            "format = 1
[presets.\"Part A\"]
questions = [\"How many?\"]
keys = [
               {{ question = \"How many?\", expected = \"{CANARY}\", tolerance = 2.0 }},
]
"
        );
        let read = |p: &Path| {
            if p == model {
                Some(
                    "<?xml version=\"1.0\" encoding=\"utf-8\"?>
<model version=\"NetLogo 7.0.4\"                      snapToGrid=\"true\">
  <code><![CDATA[to go
end
]]></code>
  <widgets>
                       </widgets>
  <info></info>
</model>
"
                    .to_owned(),
                )
            } else if p == dir.join("Patch Choice.experiments.toml") {
                Some(settings.clone())
            } else {
                None
            }
        };
        let e = export_nlogox(&model, &read).unwrap();
        let code = logos_nlogox::Nlogox::parse(e.nlogox.clone())
            .unwrap()
            .code()
            .unwrap();
        let logos_project::carry::BlockRead::Intact(block) =
            logos_project::carry::read_block(&code)
        else {
            panic!("the export has no intact block");
        };
        // The block is compressed, so the canary is looked for in what it holds, not in the file.
        let carried = block
            .files
            .iter()
            .find(|f| f.name == "Patch Choice.experiments.toml")
            .expect("the settings travel");
        assert!(
            carried.text.contains("[presets.\"Part A\"]"),
            "{}",
            carried.text
        );
        for f in &block.files {
            assert!(
                !f.text.contains(CANARY)
                    && !f.text.contains("expected")
                    && !f.text.contains("keys"),
                "{}: {}",
                f.name,
                f.text
            );
        }
        assert!(!e.nlogox.contains(CANARY));
        assert!(e.files.iter().all(|f| !f.text.contains(CANARY)));
    }

    #[test]
    fn data_and_landscape_settings_travel_to_another_folder() {
        let root = std::env::temp_dir().join(format!("logos-export-data-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (from, to) = (root.join("from"), root.join("to"));
        std::fs::create_dir_all(from.join("data/relief")).unwrap();
        std::fs::create_dir_all(from.join("data/private")).unwrap();
        std::fs::write(
            from.join("m.nlogox"),
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>
<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">
  <code><![CDATA[to go
end
]]></code>
  <widgets>
  </widgets>
  <info></info>
</model>
",
        )
        .unwrap();
        std::fs::write(
            from.join("logos.toml"),
            "[landscape]
width = 10
",
        )
        .unwrap();
        std::fs::write(from.join("ATTRIBUTION.md"), "notice").unwrap();
        std::fs::write(from.join("data/relief/relief.asc"), "ncols 1").unwrap();
        std::fs::write(
            from.join("data/relief/relief.dictionary.toml"),
            "[source]
",
        )
        .unwrap();
        std::fs::write(from.join("data/private/keep.csv"), "x").unwrap();
        let read = |p: &Path| std::fs::read_to_string(p).ok();
        let e = export_nlogox(&from.join("m.nlogox"), &read).unwrap();
        // `logos.toml` has no [project] table and still travels, in the block.
        assert!(
            e.report.features.iter().any(|f| f == "project-settings"),
            "{:?}",
            e.report.features
        );
        assert_eq!(
            e.copies,
            [
                "ATTRIBUTION.md",
                "data/relief/relief.asc",
                "data/relief/relief.dictionary.toml"
            ]
        );
        // Beside the model nothing is copied onto itself; to another folder the files arrive.
        assert_eq!(
            targets(&e, &from.join("m-netlogo.nlogox")).unwrap().len(),
            1
        );
        write_export(&e, &to.join("out.nlogox"), false).unwrap();
        assert!(to.join("data/relief/relief.asc").is_file());
        assert!(to.join("data/relief/relief.dictionary.toml").is_file());
        assert!(to.join("ATTRIBUTION.md").is_file());
        assert!(!to.join("data/private").exists());
        // A different file already there is a conflict, not overwritten unasked.
        std::fs::write(to.join("data/relief/relief.asc"), "other").unwrap();
        assert!(write_export(&e, &to.join("out.nlogox"), false).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn files_outside_the_folder_are_refused() {
        let e = Exported {
            nlogox: String::new(),
            copies: vec![],
            source_dir: PathBuf::new(),
            files: vec![ExportedFile {
                name: "../x.nls".into(),
                text: String::new(),
            }],
            report: ExportReport {
                disabled_features: vec![],
                translated_features: vec![],
                carried_features: vec![],
                features: vec![],
                compile: NOT_COMPILED.into(),
                compile_errors: vec![],
                summary: String::new(),
            },
        };
        assert!(targets(&e, Path::new("out/m.nlogox")).is_err());
    }

    #[test]
    fn the_compile_check_records_what_netlogo_said() {
        use logos_protocol::{ModelError, OpenResult, SourceSpan, WorkspaceId};
        let dir = std::env::temp_dir().join(format!("logos-compile-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let model = dir.join("m.nlogox");
        std::fs::write(
            &model,
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[__includes [ \"a.nls\" ]\nto go\n  tik\nend\n]]></code>\n  <widgets>\n  </widgets>\n  <info></info>\n</model>\n",
        )
        .unwrap();
        std::fs::write(dir.join("a.nls"), "to a\nend\n").unwrap();
        let read = |p: &Path| std::fs::read_to_string(p).ok();
        let answer = |compiled: bool| {
            move |m: &Path| {
                // NetLogo is given the export in a folder of its own, with its files.
                assert!(m.with_file_name("a.nls").is_file());
                Ok(OpenResult {
                    workspace: WorkspaceId(1),
                    model_version: None,
                    compiled,
                    errors: if compiled {
                        vec![]
                    } else {
                        vec![
                            ModelError {
                                message: "Nothing named TIK has been defined.".into(),
                                span: SourceSpan {
                                    start: 31,
                                    end: 36,
                                    file: None,
                                },
                            },
                            ModelError {
                                message: "Expected a command.".into(),
                                span: SourceSpan {
                                    start: 0,
                                    end: 1,
                                    file: Some("a.nls".into()),
                                },
                            },
                        ]
                    },
                    unsupported: vec![],
                })
            }
        };
        let mut e = export_nlogox(&model, &read).unwrap();
        assert_eq!(e.report.compile, NOT_COMPILED);
        compile_in_netlogo(&mut e, "NetLogo 7.0.4", &answer(true));
        assert_eq!(e.report.compile, "compiles in NetLogo 7.0.4");
        compile_in_netlogo(&mut e, "NetLogo 7.0.4", &answer(false));
        assert_eq!(e.report.compile, "NetLogo 7.0.4 found errors");
        assert_eq!(
            e.report.compile_errors,
            [
                "line 3: Nothing named TIK has been defined.",
                "a.nls: Expected a command."
            ]
        );
        compile_in_netlogo(&mut e, "NetLogo 7.0.4", &|_| {
            Err("NetLogo isn't installed".into())
        });
        assert_eq!(e.report.compile, "not compiled: NetLogo isn't installed");
        assert!(e.report.compile_errors.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
