//! What the layer needs from where it runs.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use logos_project::check::Environment;
use logos_protocol::ModelError;
use logos_syntax::Language;

use logos_nlogox::Nlogox;

use logos_project::flow::concept::ChartSettings;

use crate::proposals::ProposalStore;
use crate::{
    ActivityEntry, AiSettings, Approval, CallError, Category, ChartApproval, Engine, ErrorKind,
    Preview,
};

/// A call that needs the user's approval, for an approval card.
#[derive(Debug, Clone)]
pub struct ApprovalRequest {
    pub session: crate::SessionId,
    /// The project folder the session is limited to, for remembering an approval.
    pub project: Option<PathBuf>,
    pub actor: String,
    pub capability: String,
    pub description: String,
    pub categories: Vec<Category>,
    pub preview: Preview,
}

/// A change a capability made to a model's diagram file, for [`Host::chart_edited`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartEdited {
    /// The chart's name (`logos_project::flow::charts`).
    pub chart: String,
    pub actor: String,
    /// The diagram file before the change; empty when there was none.
    pub before: String,
    /// What was done, one entry for each edit.
    pub summary: Vec<String>,
    /// The blocks and edges (`[from, to]`) it added or changed, to outline.
    pub blocks: Vec<String>,
    pub edges: Vec<[String; 2]>,
}

/// Changes a parsed model in place and says what it did in a few words; the layer's edit
/// capabilities pass one to [`Host::edit_model`].
pub type ModelEdit<'a> = &'a mut dyn FnMut(&mut Nlogox) -> Result<String, CallError>;

/// The app (open buffers, its bridges) or `logos serve` (files on disk, its own bridge).
/// An edit of a notebook's text: returns the new text and a summary.
pub type NotebookEdit<'a> = &'a mut dyn FnMut(&str) -> Result<(String, String), CallError>;

pub trait Host: Send + Sync {
    /// The text Logos holds for a file: the open buffer in the app, otherwise the file on
    /// disk. `None` if it can't be read.
    fn text(&self, path: &Path) -> Option<String>;

    /// The primitive table for a list of extensions (lower case, sorted): NetLogo's, if an
    /// engine can give it. Otherwise a host may give Logos's own for an empty list
    /// (`logos_syntax::builtin::language()`), which has no extensions' primitives.
    /// `None` leaves the code parsed only for its declarations and procedures.
    fn language(&self, extensions: &[String]) -> Option<Arc<Language>>;

    /// NetLogo's compile errors for a model's code, without installing it
    /// (`workspace.check`), or `None` when no engine is available.
    fn compile(&self, model: &Path, code: &str) -> Option<Vec<ModelError>>;

    /// Python, secrets and NetLogo installs, for `project.check` and secret state, as they
    /// are for the project in `project_dir` (its own secrets as well as the user's).
    fn environment(&self, project_dir: &Path) -> Box<dyn Environment + '_>;

    /// The AI switches and provider settings. The app reports the user's; hosts for
    /// commands run in a terminal (`logos serve`, `logos mcp`) keep the default, so the
    /// switches never block them.
    fn ai(&self) -> AiSettings {
        AiSettings::default()
    }

    /// The folder where the data access the user confirmed is recorded
    /// (`logos_project::confirmed`): Logos's configuration folder. `None`: no
    /// record is kept, so no project's grants apply and no project's interpreter is started.
    fn confirmations(&self) -> Option<PathBuf> {
        None
    }

    /// Applies an edit to a model as one step and returns the model's text before and after.
    /// The app applies it to the open document, as one undo step
    /// labeled `actor`; a host without the app writes the file.
    fn edit_model(
        &self,
        model: &Path,
        actor: &str,
        edit: ModelEdit,
    ) -> Result<(String, String), CallError>;

    /// Asks the user to approve a call: an approval card in the app. `None` when there is
    /// no one to ask, and the call is refused. A host that offers "remember" for a sort of
    /// call saves it itself, and gives it back in the session's permissions next time.
    fn approve(&self, _request: &ApprovalRequest) -> Option<Approval> {
        None
    }

    /// Where proposed concept chart edits wait for the user, when this host can
    /// show them on a canvas. `None` (a host without the app): chart edits are approved like
    /// any other edit.
    fn proposals(&self) -> Option<&ProposalStore> {
        None
    }

    /// How the user wants the assistant's changes on the flowchart approved, for a
    /// host that has [`Host::proposals`].
    fn chart_approval(&self) -> ChartApproval {
        ChartApproval::default()
    }

    /// The user's settings for a new concept chart, given to a chart that has none with its
    /// first edit.
    fn chart_defaults(&self) -> Option<ChartSettings> {
        None
    }

    /// The proposals for a model's chart (by name) changed, so the canvas draws them again.
    fn proposals_changed(&self, _model: &Path, _chart: &str) {}

    /// A capability changed a model's diagram file (`flow.concept` under Auto). The app puts
    /// the file as it was in the Flowchart's Undo history and outlines what changed.
    fn chart_edited(&self, _model: &Path, _edit: &ChartEdited) {}

    /// Adds an entry to the Activity log.
    fn record(&self, entry: ActivityEntry);

    /// The Activity log's recent entries, oldest first.
    fn activity(&self) -> Vec<ActivityEntry>;

    /// NetLogo, for running models and experiments; `None` when no engine is available.
    fn engine(&self) -> Option<&dyn Engine> {
        None
    }

    /// Edits a `.ipynb` notebook file as one step labeled `actor`.
    fn edit_notebook(
        &self,
        notebook: &Path,
        _actor: &str,
        edit: NotebookEdit<'_>,
    ) -> Result<crate::Change, CallError> {
        let before = self
            .text(notebook)
            .unwrap_or_else(|| crate::notebook::empty_notebook_json("python").to_string());
        let (summary, after) = edit(&before)?;
        if after != before {
            edit_text_file(notebook, &after).map_err(|e| {
                CallError::failed(format!("cannot write {}: {e}", notebook.display()))
            })?;
        }
        Ok(crate::Change::between(notebook, summary, &before, &after))
    }

    /// Runs a cell (or all cells when `index` is `None`) of `notebook` on its kernel and
    /// writes the outputs back to the notebook.
    fn run_notebook(
        &self,
        notebook: &Path,
        project_dir: &Path,
        index: Option<usize>,
        _actor: &str,
    ) -> Result<Vec<crate::notebook::NotebookCell>, CallError> {
        let before = self
            .text(notebook)
            .ok_or_else(|| CallError::not_found(format!("cannot read {}", notebook.display())))?;
        let (after, cells) =
            crate::notebook::execute_notebook(notebook, project_dir, &before, index, None)?;
        if after != before {
            edit_text_file(notebook, &after).map_err(|e| {
                CallError::failed(format!("cannot write {}: {e}", notebook.display()))
            })?;
        }
        Ok(cells)
    }
}

/// Reads, edits and writes a model file: the edit for hosts without open documents.
pub fn edit_file(model: &Path, edit: ModelEdit) -> Result<(String, String), CallError> {
    let before = std::fs::read_to_string(model)
        .map_err(|e| CallError::not_found(format!("cannot read {}: {e}", model.display())))?;
    let mut m = Nlogox::parse(before.clone())
        .map_err(|e| CallError::failed(format!("{} is not a model file: {e}", model.display())))?;
    edit(&mut m)?;
    let after = m.into_text();
    if after != before {
        // Write a temporary file next to the model, then rename, so a crash never leaves
        // half a model.
        let tmp = model.with_extension("nlogox.logos-tmp");
        std::fs::write(&tmp, &after)
            .and_then(|_| std::fs::rename(&tmp, model))
            .map_err(|e| {
                CallError::new(
                    ErrorKind::Failed,
                    format!("cannot write {}: {e}", model.display()),
                )
            })?;
    }
    Ok((before, after))
}

/// Writes a whole text file next to a model (a settings file) through a temporary file, so
/// a crash never leaves half of it.
pub fn edit_text_file(path: &Path, text: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("logos-tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// A host that reads files from disk and has no engine: reads that need NetLogo's compiler
/// answer with what Logos's parser alone can tell. Code without extensions is parsed with
/// Logos's own primitive table; code with extensions only for its declarations and
/// procedures.
pub struct DiskHost {
    environment: Box<dyn Environment + Send + Sync>,
    activity: Mutex<Vec<ActivityEntry>>,
    confirmations: Option<PathBuf>,
}

/// How many Activity entries a disk host keeps.
const ACTIVITY_KEPT: usize = 1000;

impl DiskHost {
    /// A disk host that keeps no record of confirmed data access, so no grants apply; see
    /// [`DiskHost::confirming_in`].
    pub fn new(environment: Box<dyn Environment + Send + Sync>) -> DiskHost {
        DiskHost {
            environment,
            activity: Mutex::new(Vec::new()),
            confirmations: None,
        }
    }

    /// Reads the data access the user confirmed from this folder ([`Host::confirmations`]).
    pub fn confirming_in(mut self, folder: Option<PathBuf>) -> DiskHost {
        self.confirmations = folder;
        self
    }
}

impl Host for DiskHost {
    fn text(&self, path: &Path) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }

    fn language(&self, extensions: &[String]) -> Option<Arc<Language>> {
        extensions.is_empty().then(logos_syntax::builtin::language)
    }

    fn compile(&self, _model: &Path, _code: &str) -> Option<Vec<ModelError>> {
        None
    }

    fn environment(&self, _project_dir: &Path) -> Box<dyn Environment + '_> {
        Box::new(Shared(self.environment.as_ref()))
    }

    fn confirmations(&self) -> Option<PathBuf> {
        self.confirmations.clone()
    }

    fn edit_model(
        &self,
        model: &Path,
        _actor: &str,
        edit: ModelEdit,
    ) -> Result<(String, String), CallError> {
        edit_file(model, edit)
    }

    fn record(&self, entry: ActivityEntry) {
        let mut a = self.activity.lock().unwrap();
        a.push(entry);
        let extra = a.len().saturating_sub(ACTIVITY_KEPT);
        a.drain(..extra);
    }

    fn activity(&self) -> Vec<ActivityEntry> {
        self.activity.lock().unwrap().clone()
    }
}

/// An environment lent for one call.
struct Shared<'a>(&'a (dyn Environment + Send + Sync));

impl Environment for Shared<'_> {
    fn run_python(&self, interpreter: &str, args: &[&str]) -> Option<String> {
        self.0.run_python(interpreter, args)
    }

    fn has_secret(&self, name: &str) -> bool {
        self.0.has_secret(name)
    }

    fn netlogo_home(&self, version: &str) -> Option<PathBuf> {
        self.0.netlogo_home(version)
    }
}

/// An environment with nothing in it: no Python, no secrets, no NetLogo.
pub struct NoEnvironment;

impl Environment for NoEnvironment {
    fn run_python(&self, _interpreter: &str, _args: &[&str]) -> Option<String> {
        None
    }

    fn has_secret(&self, _name: &str) -> bool {
        false
    }

    fn netlogo_home(&self, _version: &str) -> Option<PathBuf> {
        None
    }
}
