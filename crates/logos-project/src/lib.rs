//! Logos projects.
//!
//! A project is a folder with one NetLogo model and the files it uses. `logos.toml`, next to
//! the model, describes them. The model file is never changed to make it part of a project, so
//! the folder still opens in NetLogo.
//!
//! [`Project`] reads `logos.toml` into typed values and writes changes back through
//! `toml_edit`, so comments, formatting, key order and keys Logos doesn't know are kept.

pub mod access;
pub mod audit;
pub mod background;
pub mod carry;
pub mod check;
pub mod confirmed;
pub mod derived;
pub mod detect;
pub mod dictionary;
pub mod flow;
pub mod odd;
pub mod odd_draft;
pub mod publication;
pub mod sensitivity;
pub mod split;

use std::fmt;
use std::path::{Path, PathBuf};

use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, TableLike, value};

pub use dictionary::{Column, DataDictionary};
pub use sensitivity::{Class, Cluster, Permission, Sensitivity, Transform};

/// The project file's name.
pub const PROJECT_FILE: &str = "logos.toml";

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("cannot read {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("cannot write {path}: {source}")]
    Write {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{0} is not valid TOML: {1}")]
    Toml(PathBuf, String),
    #[error("{0}: {1}")]
    Invalid(String, String),
}

/// What a file is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Data the model reads.
    Input,
    /// Files the model or its experiments write.
    Output,
    /// Code the model runs: `.nls` includes, Python modules.
    Code,
    /// Settings files.
    Config,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Input => "input",
            Role::Output => "output",
            Role::Code => "code",
            Role::Config => "config",
        }
    }

    fn parse(s: &str) -> Option<Role> {
        Some(match s {
            "input" => Role::Input,
            "output" => Role::Output,
            "code" => Role::Code,
            "config" => Role::Config,
            _ => return None,
        })
    }
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One `[[files]]` entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    /// Relative to the project folder, with `/` separators.
    pub path: String,
    pub role: Role,
    pub description: Option<String>,
    /// A data dictionary file for this file (see [`DataDictionary`]).
    pub dictionary: Option<String>,
    /// For code files, for example `python` or `netlogo`.
    pub language: Option<String>,
}

impl FileEntry {
    pub fn new(path: impl Into<String>, role: Role) -> FileEntry {
        FileEntry {
            path: path.into(),
            role,
            description: None,
            dictionary: None,
            language: None,
        }
    }
}

/// The `[python]` table, for models that use the `py` extension.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Python {
    /// A requirements file, relative to the project folder.
    pub requirements: Option<String>,
    /// A Python interpreter to use; `None` lets Logos find one.
    pub interpreter: Option<String>,
}

/// One `[[authors]]` entry: who made the model and its results, for what Logos publishes
/// (the RO-Crate description of exported replies).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Author {
    pub name: String,
    /// An ORCID iD, `0000-0002-1825-0097`, checked when read.
    pub orcid: Option<String>,
}

/// Whether `id` is an ORCID iD: four groups of four digits, the last character a digit or
/// `X` that matches the ISO 7064 11-2 check of the others.
pub fn is_orcid(id: &str) -> bool {
    let chars: Vec<char> = id.chars().filter(|c| *c != '-').collect();
    let groups_ok =
        id.len() == 19 && id.split('-').all(|g| g.len() == 4) && id.split('-').count() == 4;
    if !groups_ok || chars.len() != 16 || !chars[..15].iter().all(char::is_ascii_digit) {
        return false;
    }
    let total = chars[..15]
        .iter()
        .fold(0u32, |t, c| (t + c.to_digit(10).unwrap()) * 2);
    let check = (12 - total % 11) % 11;
    let expected = if check == 10 {
        'X'
    } else {
        char::from_digit(check, 10).unwrap()
    };
    chars[15] == expected
}

/// The `[secrets]` table: names only. Values live in the credential store.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Secrets {
    pub required: Vec<String>,
    pub optional: Vec<String>,
}

/// Where a split model's sections live.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitMode {
    /// Marked sections inside the model's code (`; --- @logos:section <name> ---`).
    Sections,
    /// `.nls` files listed in `__includes`.
    Includes,
}

impl SplitMode {
    pub fn as_str(self) -> &'static str {
        match self {
            SplitMode::Sections => "sections",
            SplitMode::Includes => "includes",
        }
    }
}

/// Which engine runs the project's model: NetLogo 7.0.4, the reference engine and the
/// default, or the native engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EngineKind {
    #[default]
    NetLogo,
    Native,
}

impl EngineKind {
    pub fn as_str(self) -> &'static str {
        match self {
            EngineKind::NetLogo => "netlogo",
            EngineKind::Native => "native",
        }
    }

    pub fn parse(s: &str) -> Option<EngineKind> {
        match s.trim().to_ascii_lowercase().as_str() {
            "netlogo" => Some(EngineKind::NetLogo),
            "native" => Some(EngineKind::Native),
            _ => None,
        }
    }
}

/// Parallel mode on the native engine: off, the default; `exact`, which runs
/// the asks whose agents draw no random numbers on several threads and gives NetLogo's
/// results; or `fast`, which runs the asks whose agents draw on several threads too, each
/// agent drawing from a generator of its own, so the results are reproducible but differ from
/// NetLogo's wherever agents draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ParallelSetting {
    #[default]
    Off,
    Exact,
    Fast,
}

impl ParallelSetting {
    pub fn as_str(self) -> &'static str {
        match self {
            ParallelSetting::Off => "off",
            ParallelSetting::Exact => "exact",
            ParallelSetting::Fast => "fast",
        }
    }

    pub fn parse(s: &str) -> Option<ParallelSetting> {
        match s.trim().to_ascii_lowercase().as_str() {
            "off" => Some(ParallelSetting::Off),
            "exact" => Some(ParallelSetting::Exact),
            "fast" => Some(ParallelSetting::Fast),
            _ => None,
        }
    }
}

/// The `[code.split]` table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeSplit {
    pub mode: SplitMode,
    /// For includes, the folder of the `.nls` files, relative to the project; empty for the
    /// project folder.
    pub folder: String,
}

/// A project: its folder and its `logos.toml`.
#[derive(Debug, Clone)]
pub struct Project {
    dir: PathBuf,
    doc: DocumentMut,
}

impl Project {
    /// A new project for `model` (a file name in `dir`). Nothing is written until [`save`].
    ///
    /// [`save`]: Project::save
    pub fn new(dir: impl Into<PathBuf>, model: &str) -> Result<Project, ProjectError> {
        check_relative_path("model", model)?;
        let mut doc = DocumentMut::new();
        let mut project = Table::new();
        project.insert("model", value(model));
        doc.insert("project", Item::Table(project));
        let mut p = Project {
            dir: dir.into(),
            doc,
        };
        p.ensure_id()?;
        Ok(p)
    }

    /// Reads `logos.toml` from `dir`.
    pub fn open(dir: impl Into<PathBuf>) -> Result<Project, ProjectError> {
        let dir = dir.into();
        let path = dir.join(PROJECT_FILE);
        let text = std::fs::read_to_string(&path).map_err(|source| ProjectError::Read {
            path: path.clone(),
            source,
        })?;
        Project::parse(dir, &text).map_err(|e| match e {
            ProjectError::Toml(_, m) => ProjectError::Toml(path, m),
            e => e,
        })
    }

    /// Reads `logos.toml` from `dir` for publishing. A landscape model's `logos.toml` has no
    /// `[project] model` line; when `dir` holds exactly one `.nlogox` file, that is the model,
    /// and the project is read with that line added (in memory: nothing is written).
    pub fn open_for_publishing(dir: impl Into<PathBuf>) -> Result<Project, ProjectError> {
        let dir = dir.into();
        let path = dir.join(PROJECT_FILE);
        let text = std::fs::read_to_string(&path).map_err(|source| ProjectError::Read {
            path: path.clone(),
            source,
        })?;
        let Ok(mut doc) = text.parse::<DocumentMut>() else {
            return Project::open(dir);
        };
        let names_model = doc.get("project").and_then(|p| p.get("model")).is_some();
        if !names_model && doc.get("landscape").is_some() {
            let models: Vec<String> = std::fs::read_dir(&dir)
                .map(|entries| {
                    entries
                        .filter_map(Result::ok)
                        .map(|e| e.file_name().to_string_lossy().into_owned())
                        .filter(|n| n.to_ascii_lowercase().ends_with(".nlogox"))
                        .collect()
                })
                .unwrap_or_default();
            if let [model] = models.as_slice() {
                if doc.get("project").is_none() {
                    doc.insert("project", Item::Table(Table::new()));
                }
                doc["project"]["model"] = value(model.as_str());
                return Project::parse(dir, &doc.to_string()).map_err(|e| match e {
                    ProjectError::Toml(_, m) => ProjectError::Toml(path, m),
                    e => e,
                });
            }
        }
        Project::open(dir)
    }

    /// Reads `logos.toml` from `dir` for the app, which knows which model file is open. A
    /// landscape model's `logos.toml` has no `[project] model` line; when it is missing, the
    /// open model's file name is used (in memory: nothing is written).
    pub fn open_for_model(
        dir: impl Into<PathBuf>,
        model_file: &str,
    ) -> Result<Project, ProjectError> {
        let dir = dir.into();
        let path = dir.join(PROJECT_FILE);
        let text = std::fs::read_to_string(&path).map_err(|source| ProjectError::Read {
            path: path.clone(),
            source,
        })?;
        if let Ok(mut doc) = text.parse::<DocumentMut>() {
            let names_model = doc.get("project").and_then(|p| p.get("model")).is_some();
            if !names_model && !model_file.is_empty() {
                if doc.get("project").is_none() {
                    doc.insert("project", Item::Table(Table::new()));
                }
                doc["project"]["model"] = value(model_file);
                return Project::parse(dir, &doc.to_string()).map_err(|e| match e {
                    ProjectError::Toml(_, m) => ProjectError::Toml(path, m),
                    e => e,
                });
            }
        }
        Project::open(dir)
    }

    /// Parses `logos.toml` text for a project in `dir`, and checks it.
    pub fn parse(dir: impl Into<PathBuf>, text: &str) -> Result<Project, ProjectError> {
        let doc: DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| {
            ProjectError::Toml(PROJECT_FILE.into(), e.to_string())
        })?;
        let p = Project {
            dir: dir.into(),
            doc,
        };
        p.model()?;
        p.files()?;
        p.python()?;
        p.secrets()?;
        p.authors()?;
        Ok(p)
    }

    /// Writes `logos.toml` to the project folder.
    pub fn save(&self) -> Result<(), ProjectError> {
        let path = self.dir.join(PROJECT_FILE);
        std::fs::write(&path, self.to_toml()).map_err(|source| ProjectError::Write { path, source })
    }

    /// The `logos.toml` text, with everything Logos didn't change as it was.
    pub fn to_toml(&self) -> String {
        self.doc.to_string()
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The model file name, relative to the project folder.
    pub fn model(&self) -> Result<String, ProjectError> {
        let m = self
            .doc
            .get("project")
            .and_then(|p| p.get("model"))
            .ok_or_else(|| invalid("project.model", "missing"))?;
        let m = m
            .as_str()
            .ok_or_else(|| invalid("project.model", "must be a string"))?;
        check_relative_path("project.model", m)?;
        Ok(m.to_owned())
    }

    /// The model file's full path.
    pub fn model_path(&self) -> Result<PathBuf, ProjectError> {
        Ok(self.dir.join(self.model()?))
    }

    /// The NetLogo version the project was written for, for example `netlogo-7.0.4` (the
    /// Project page's "Written for"). It doesn't choose the engine that runs the model:
    /// [`Project::engine_kind`] does, else the user's settings.
    pub fn engine(&self) -> Option<String> {
        self.doc
            .get("project")
            .and_then(|p| p.get("engine"))
            .and_then(Item::as_str)
            .map(str::to_owned)
    }

    /// The project's id, used to keep its secrets apart from other projects'. It
    /// stays the same when the folder is moved or renamed.
    pub fn id(&self) -> Option<String> {
        self.doc
            .get("project")
            .and_then(|p| p.get("id"))
            .and_then(Item::as_str)
            .map(str::to_owned)
    }

    /// The project's id, creating a random one if there is none. Returns whether one was
    /// created (the caller then saves `logos.toml`).
    pub fn ensure_id(&mut self) -> Result<(String, bool), ProjectError> {
        if let Some(id) = self.id() {
            return Ok((id, false));
        }
        let mut b = [0u8; 16];
        getrandom::fill(&mut b).map_err(|e| invalid("project.id", &e.to_string()))?;
        let id: String = b.iter().map(|x| format!("{x:02x}")).collect();
        self.project_table()["id"] = value(&id);
        Ok((id, true))
    }

    pub fn set_engine(&mut self, engine: &str) {
        self.project_table()["engine"] = value(engine);
    }

    /// The `[engine]` table, if there is one.
    fn engine_table(&self) -> Result<Option<&dyn TableLike>, ProjectError> {
        self.doc
            .get("engine")
            .map(|item| {
                item.as_table_like()
                    .ok_or_else(|| invalid("engine", "must be a table"))
            })
            .transpose()
    }

    /// Sets a key of `[engine]`, or removes it for `None`, and the table when it is left empty.
    fn set_engine_key(&mut self, key: &str, item: Option<Item>) {
        match item {
            None => {
                if let Some(t) = self.doc.get_mut("engine").and_then(Item::as_table_mut) {
                    t.remove(key);
                    if t.is_empty() {
                        self.doc.remove("engine");
                    }
                }
            }
            Some(item) => {
                let t = self
                    .doc
                    .entry("engine")
                    .or_insert(Item::Table(Table::new()))
                    .as_table_mut()
                    .expect("engine is a table (checked when read)");
                t[key] = item;
            }
        }
    }

    /// `[engine] kind`: the engine the project asks for, if it says. Without it the
    /// default, NetLogo, runs the model.
    pub fn engine_kind(&self) -> Result<Option<EngineKind>, ProjectError> {
        let Some(t) = self.engine_table()? else {
            return Ok(None);
        };
        match t.get("kind").and_then(Item::as_str) {
            None => Ok(None),
            Some(k) => EngineKind::parse(k).map(Some).ok_or_else(|| {
                invalid(
                    "engine.kind",
                    &format!(
                        "\"{k}\" is an engine this version of Logos doesn't know; it knows \"netlogo\" and \"native\". Update Logos, or choose one of those"
                    ),
                )
            }),
        }
    }

    /// Sets `[engine] kind`, or removes it for `None` (the default engine).
    pub fn set_engine_kind(&mut self, kind: Option<EngineKind>) {
        self.set_engine_key("kind", kind.map(|k| value(k.as_str())));
    }

    /// `[engine] parallel`: parallel mode on the native engine, if the project says
    /// ([`ParallelSetting`]). It has no effect on NetLogo.
    pub fn engine_parallel(&self) -> Result<Option<ParallelSetting>, ProjectError> {
        let Some(t) = self.engine_table()? else {
            return Ok(None);
        };
        match t.get("parallel") {
            None => Ok(None),
            Some(item) => item
                .as_str()
                .and_then(ParallelSetting::parse)
                .map(Some)
                .ok_or_else(|| {
                    invalid("engine.parallel", "must be \"off\", \"exact\" or \"fast\"")
                }),
        }
    }

    /// Sets `[engine] parallel`, or removes it for `None`.
    pub fn set_engine_parallel(&mut self, parallel: Option<ParallelSetting>) {
        self.set_engine_key("parallel", parallel.map(|p| value(p.as_str())));
    }

    /// `[engine] gpu`: whether the native engine runs `diffuse` and `diffuse4` on a GPU, if
    /// the project says. The results are the same as on the CPU.
    pub fn engine_gpu(&self) -> Result<Option<bool>, ProjectError> {
        let Some(t) = self.engine_table()? else {
            return Ok(None);
        };
        match t.get("gpu") {
            None => Ok(None),
            Some(item) => item
                .as_bool()
                .map(Some)
                .ok_or_else(|| invalid("engine.gpu", "must be true or false")),
        }
    }

    /// Sets `[engine] gpu`, or removes it for `None`.
    pub fn set_engine_gpu(&mut self, gpu: Option<bool>) {
        self.set_engine_key("gpu", gpu.map(value));
    }

    /// `[engine] jit`: whether the native engine compiles hot procedures to machine code as
    /// they run, if the project says; without it Settings decides, and then the engine's
    /// default (on under x86-64 Windows and Linux). The results are the same.
    pub fn engine_jit(&self) -> Result<Option<bool>, ProjectError> {
        let Some(t) = self.engine_table()? else {
            return Ok(None);
        };
        match t.get("jit") {
            None => Ok(None),
            Some(item) => item
                .as_bool()
                .map(Some)
                .ok_or_else(|| invalid("engine.jit", "must be true or false")),
        }
    }

    /// Sets `[engine] jit`, or removes it for `None`.
    pub fn set_engine_jit(&mut self, jit: Option<bool>) {
        self.set_engine_key("jit", jit.map(value));
    }

    pub fn files(&self) -> Result<Vec<FileEntry>, ProjectError> {
        let Some(item) = self.doc.get("files") else {
            return Ok(Vec::new());
        };
        let tables = item
            .as_array_of_tables()
            .ok_or_else(|| invalid("files", "must be an array of tables ([[files]])"))?;
        tables
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let at = |key: &str| format!("files[{i}].{key}");
                let path = string(t, "path", &at("path"))?
                    .ok_or_else(|| invalid(&at("path"), "missing"))?;
                check_relative_path(&at("path"), &path)?;
                let role = string(t, "role", &at("role"))?
                    .ok_or_else(|| invalid(&at("role"), "missing"))?;
                let role = Role::parse(&role)
                    .ok_or_else(|| invalid(&at("role"), "must be input, output, code or config"))?;
                let dictionary = string(t, "dictionary", &at("dictionary"))?;
                if let Some(d) = &dictionary {
                    check_relative_path(&at("dictionary"), d)?;
                }
                Ok(FileEntry {
                    path,
                    role,
                    description: string(t, "description", &at("description"))?,
                    dictionary,
                    language: string(t, "language", &at("language"))?,
                })
            })
            .collect()
    }

    /// Adds a file, or updates the entry with the same path. Keys of an existing entry that
    /// Logos doesn't know are kept.
    pub fn set_file(&mut self, file: &FileEntry) -> Result<(), ProjectError> {
        check_relative_path("path", &file.path)?;
        let files = self
            .doc
            .entry("files")
            .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
            .as_array_of_tables_mut()
            .ok_or_else(|| invalid("files", "must be an array of tables ([[files]])"))?;
        let existing = files
            .iter()
            .position(|t| t.get("path").and_then(Item::as_str) == Some(file.path.as_str()));
        let table = match existing {
            Some(i) => files.get_mut(i).unwrap(),
            None => {
                files.push(Table::new());
                files.get_mut(files.len() - 1).unwrap()
            }
        };
        table["path"] = value(&file.path);
        table["role"] = value(file.role.as_str());
        set_optional(table, "description", file.description.as_deref());
        set_optional(table, "dictionary", file.dictionary.as_deref());
        set_optional(table, "language", file.language.as_deref());
        Ok(())
    }

    /// Removes the entry for `path`. Returns whether there was one.
    pub fn remove_file(&mut self, path: &str) -> bool {
        let Some(files) = self
            .doc
            .get_mut("files")
            .and_then(Item::as_array_of_tables_mut)
        else {
            return false;
        };
        let before = files.len();
        files.retain(|t| t.get("path").and_then(Item::as_str) != Some(path));
        before != files.len()
    }

    pub fn python(&self) -> Result<Option<Python>, ProjectError> {
        let Some(item) = self.doc.get("python") else {
            return Ok(None);
        };
        let t = item
            .as_table()
            .ok_or_else(|| invalid("python", "must be a table"))?;
        let empty_is_none = |s: Option<String>| s.filter(|s| !s.is_empty());
        Ok(Some(Python {
            requirements: empty_is_none(string(t, "requirements", "python.requirements")?),
            interpreter: empty_is_none(string(t, "interpreter", "python.interpreter")?),
        }))
    }

    pub fn set_python(&mut self, python: &Python) {
        let t = self
            .doc
            .entry("python")
            .or_insert(Item::Table(Table::new()))
            .as_table_mut()
            .expect("python is a table (checked when read)");
        set_optional(t, "requirements", python.requirements.as_deref());
        set_optional(t, "interpreter", python.interpreter.as_deref());
    }

    /// The `[[authors]]`, in order.
    pub fn authors(&self) -> Result<Vec<Author>, ProjectError> {
        let Some(item) = self.doc.get("authors") else {
            return Ok(Vec::new());
        };
        let tables = item
            .as_array_of_tables()
            .ok_or_else(|| invalid("authors", "must be [[authors]] tables"))?;
        tables
            .iter()
            .map(|t| {
                let name = string(t, "name", "authors.name")?
                    .filter(|n| !n.trim().is_empty())
                    .ok_or_else(|| invalid("authors.name", "missing"))?;
                let orcid = string(t, "orcid", "authors.orcid")?.filter(|o| !o.is_empty());
                if let Some(o) = &orcid
                    && !is_orcid(o)
                {
                    return Err(invalid(
                        "authors.orcid",
                        &format!("{o} isn't an ORCID iD (0000-0000-0000-0000)"),
                    ));
                }
                Ok(Author { name, orcid })
            })
            .collect()
    }

    /// Replaces the `[[authors]]`.
    pub fn set_authors(&mut self, authors: &[Author]) -> Result<(), ProjectError> {
        let mut tables = ArrayOfTables::new();
        for a in authors {
            if a.name.trim().is_empty() {
                return Err(invalid("authors.name", "missing"));
            }
            if let Some(o) = &a.orcid
                && !is_orcid(o)
            {
                return Err(invalid(
                    "authors.orcid",
                    &format!("{o} isn't an ORCID iD (0000-0000-0000-0000)"),
                ));
            }
            let mut t = Table::new();
            t.insert("name", value(a.name.trim()));
            set_optional(&mut t, "orcid", a.orcid.as_deref());
            tables.push(t);
        }
        if tables.is_empty() {
            self.doc.remove("authors");
        } else {
            self.doc.insert("authors", Item::ArrayOfTables(tables));
        }
        Ok(())
    }

    pub fn secrets(&self) -> Result<Secrets, ProjectError> {
        let Some(item) = self.doc.get("secrets") else {
            return Ok(Secrets::default());
        };
        let t = item
            .as_table()
            .ok_or_else(|| invalid("secrets", "must be a table"))?;
        Ok(Secrets {
            required: names(t, "required", "secrets.required")?,
            optional: names(t, "optional", "secrets.optional")?,
        })
    }

    pub fn set_secrets(&mut self, secrets: &Secrets) -> Result<(), ProjectError> {
        for n in secrets.required.iter().chain(&secrets.optional) {
            check_secret_name(n)?;
        }
        let t = self
            .doc
            .entry("secrets")
            .or_insert(Item::Table(Table::new()))
            .as_table_mut()
            .expect("secrets is a table (checked when read)");
        t["required"] = value(Array::from_iter(
            secrets.required.iter().map(String::as_str),
        ));
        t["optional"] = value(Array::from_iter(
            secrets.optional.iter().map(String::as_str),
        ));
        Ok(())
    }

    /// `[code.split]`: how the model's code sections are kept, if it is split.
    pub fn code_split(&self) -> Result<Option<CodeSplit>, ProjectError> {
        let Some(item) = self.doc.get("code").and_then(|c| c.get("split")) else {
            return Ok(None);
        };
        let t = item
            .as_table_like()
            .ok_or_else(|| invalid("code.split", "must be a table"))?;
        let mode = match t.get("mode").and_then(Item::as_str).unwrap_or("sections") {
            "sections" => SplitMode::Sections,
            "includes" => SplitMode::Includes,
            other => {
                return Err(invalid(
                    "code.split.mode",
                    &format!("must be \"sections\" or \"includes\", not \"{other}\""),
                ));
            }
        };
        let folder = t
            .get("folder")
            .and_then(Item::as_str)
            .unwrap_or("")
            .to_owned();
        Ok(Some(CodeSplit { mode, folder }))
    }

    /// Sets `[code.split]`, or removes it for `None`.
    pub fn set_code_split(&mut self, split: Option<&CodeSplit>) {
        let code = self
            .doc
            .entry("code")
            .or_insert(Item::Table(Table::new()))
            .as_table_mut()
            .expect("code is a table");
        code.set_implicit(true);
        match split {
            None => {
                code.remove("split");
            }
            Some(s) => {
                let t = code
                    .entry("split")
                    .or_insert(Item::Table(Table::new()))
                    .as_table_mut()
                    .expect("code.split is a table (checked when read)");
                t["mode"] = value(s.mode.as_str());
                set_optional(
                    t,
                    "folder",
                    Some(s.folder.as_str()).filter(|f| !f.is_empty()),
                );
            }
        }
        if code.is_empty() {
            self.doc.remove("code");
        }
    }

    fn project_table(&mut self) -> &mut Table {
        self.doc
            .entry("project")
            .or_insert(Item::Table(Table::new()))
            .as_table_mut()
            .expect("project is a table")
    }
}

fn invalid(key: &str, message: &str) -> ProjectError {
    ProjectError::Invalid(key.to_owned(), message.to_owned())
}

fn string(t: &Table, key: &str, name: &str) -> Result<Option<String>, ProjectError> {
    match t.get(key) {
        None => Ok(None),
        Some(i) => i
            .as_str()
            .map(|s| Some(s.to_owned()))
            .ok_or_else(|| invalid(name, "must be a string")),
    }
}

fn names(t: &Table, key: &str, name: &str) -> Result<Vec<String>, ProjectError> {
    let Some(item) = t.get(key) else {
        return Ok(Vec::new());
    };
    let arr = item
        .as_array()
        .ok_or_else(|| invalid(name, "must be a list of names"))?;
    arr.iter()
        .map(|v| {
            let s = v
                .as_str()
                .ok_or_else(|| invalid(name, "must be a list of names"))?;
            check_secret_name(s)?;
            Ok(s.to_owned())
        })
        .collect()
}

fn set_optional(t: &mut Table, key: &str, v: Option<&str>) {
    match v {
        Some(v) => {
            t[key] = value(v);
        }
        None => {
            t.remove(key);
        }
    }
}

/// Paths in `logos.toml` are relative to the project folder, use `/`, and stay inside it.
fn check_relative_path(key: &str, p: &str) -> Result<(), ProjectError> {
    let bad = p.is_empty()
        || p.contains('\\')
        || p.starts_with('/')
        || p.split('/').any(|seg| seg == ".." || seg.is_empty())
        || (p.len() >= 2 && p.as_bytes()[1] == b':');
    if bad {
        return Err(invalid(
            key,
            &format!("`{p}` must be a relative path inside the project folder, with / separators"),
        ));
    }
    Ok(())
}

/// Secret names are environment variable names: letters, digits and `_`, not starting with a
/// digit.
fn check_secret_name(n: &str) -> Result<(), ProjectError> {
    let ok = !n.is_empty()
        && !n.as_bytes()[0].is_ascii_digit()
        && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if !ok {
        return Err(invalid(
            "secrets",
            &format!("`{n}` is not an environment variable name"),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn authors_round_trip_and_orcids_are_checked() {
        assert!(super::is_orcid("0000-0002-1825-0097"));
        assert!(super::is_orcid("0000-0002-1694-233X"));
        assert!(!super::is_orcid("0000-0002-1825-0098"));
        assert!(!super::is_orcid("0000000218250097"));
        let mut p = super::Project::new("/p", "m.nlogox").unwrap();
        assert!(p.authors().unwrap().is_empty());
        let a = vec![
            super::Author {
                name: "Ada Lovelace".into(),
                orcid: Some("0000-0002-1825-0097".into()),
            },
            super::Author {
                name: "B. Herder".into(),
                orcid: None,
            },
        ];
        p.set_authors(&a).unwrap();
        let text = p.to_toml();
        assert!(text.contains("[[authors]]"), "{text}");
        let again = super::Project::parse("/p", &text).unwrap();
        assert_eq!(again.authors().unwrap(), a);
        let bad = text.replace("1825-0097", "1825-0098");
        assert!(super::Project::parse("/p", &bad).is_err());
        assert!(
            p.set_authors(&[super::Author {
                name: " ".into(),
                orcid: None
            }])
            .is_err()
        );
    }

    use super::*;

    const EXAMPLE: &str = r#"# AA4 project
[project]
model = "AA4-Combined.nlogox"
engine = "netlogo-7.0.4"
future-key = { kept = true }   # a key Logos doesn't know

[[files]]
path = "data/water.txt"
role = "input"
description = "Water sources by period"
dictionary = "data/water.dictionary.toml"
checksum-note = "unknown key, kept"

[[files]]
path = "mastoc_llm_bridge.py"
role = "code"
language = "python"

[python]
requirements = "requirements.txt"
interpreter = ""

[secrets]
required = ["ANTHROPIC_API_KEY"]
optional = ["OPENAI_API_KEY"]

[some-future-section]
x = 1
"#;

    fn project() -> Project {
        Project::parse("proj", EXAMPLE).unwrap()
    }

    #[test]
    fn reads_every_section() {
        let p = project();
        assert_eq!(p.model().unwrap(), "AA4-Combined.nlogox");
        assert_eq!(
            p.model_path().unwrap(),
            Path::new("proj/AA4-Combined.nlogox")
        );
        assert_eq!(p.engine().as_deref(), Some("netlogo-7.0.4"));
        let files = p.files().unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].role, Role::Input);
        assert_eq!(
            files[0].dictionary.as_deref(),
            Some("data/water.dictionary.toml")
        );
        assert_eq!(files[1].language.as_deref(), Some("python"));
        let py = p.python().unwrap().unwrap();
        assert_eq!(py.requirements.as_deref(), Some("requirements.txt"));
        assert_eq!(py.interpreter, None, "empty means let Logos find one");
        let s = p.secrets().unwrap();
        assert_eq!(s.required, ["ANTHROPIC_API_KEY"]);
        assert_eq!(s.optional, ["OPENAI_API_KEY"]);
    }

    #[test]
    fn unmodified_round_trip_is_identical() {
        assert_eq!(project().to_toml(), EXAMPLE);
    }

    #[test]
    fn edits_keep_comments_and_unknown_keys() {
        let mut p = project();
        p.set_engine("netlogo-7.0.5");
        let mut f = p.files().unwrap()[0].clone();
        f.description = Some("Water sources".into());
        p.set_file(&f).unwrap();
        p.set_file(&FileEntry::new("data/map.txt", Role::Input))
            .unwrap();
        assert!(p.remove_file("mastoc_llm_bridge.py"));
        assert!(!p.remove_file("nope.txt"));
        p.set_secrets(&Secrets {
            required: vec!["ANTHROPIC_API_KEY".into(), "OLLAMA_HOST".into()],
            optional: vec![],
        })
        .unwrap();
        let text = p.to_toml();
        for kept in [
            "# AA4 project",
            "future-key = { kept = true }   # a key Logos doesn't know",
            "checksum-note = \"unknown key, kept\"",
            "[some-future-section]\nx = 1",
        ] {
            assert!(text.contains(kept), "lost `{kept}`:\n{text}");
        }
        let q = Project::parse("proj", &text).unwrap();
        assert_eq!(q.engine().as_deref(), Some("netlogo-7.0.5"));
        let files = q.files().unwrap();
        assert_eq!(
            files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(),
            ["data/water.txt", "data/map.txt"]
        );
        assert_eq!(files[0].description.as_deref(), Some("Water sources"));
        assert_eq!(
            q.secrets().unwrap().required,
            ["ANTHROPIC_API_KEY", "OLLAMA_HOST"]
        );
    }

    #[test]
    fn new_project_writes_and_reads_back() {
        let dir = std::env::temp_dir().join(format!("logos project test {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = Project::new(&dir, "Model One.nlogox").unwrap();
        p.set_file(&FileEntry::new("Data/in put.csv", Role::Input))
            .unwrap();
        p.set_python(&Python {
            requirements: Some("requirements.txt".into()),
            interpreter: None,
        });
        p.save().unwrap();
        let q = Project::open(&dir).unwrap();
        assert_eq!(q.model().unwrap(), "Model One.nlogox");
        assert_eq!(q.files().unwrap()[0].path, "Data/in put.csv");
        assert_eq!(
            q.python().unwrap().unwrap().requirements.as_deref(),
            Some("requirements.txt")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn open_for_model_fills_a_missing_model_line_in_memory_only() {
        let dir = tempfile::tempdir().unwrap();
        let text = "[landscape.world]
name = \"x\"
";
        std::fs::write(dir.path().join(PROJECT_FILE), text).unwrap();
        assert!(Project::open(dir.path()).is_err());
        let p = Project::open_for_model(dir.path(), "m.nlogox").unwrap();
        assert_eq!(p.model().unwrap(), "m.nlogox");
        assert_eq!(
            std::fs::read_to_string(dir.path().join(PROJECT_FILE)).unwrap(),
            text
        );
        // a model line that is there wins
        std::fs::write(
            dir.path().join(PROJECT_FILE),
            "[project]
model = \"a.nlogox\"
",
        )
        .unwrap();
        assert_eq!(
            Project::open_for_model(dir.path(), "m.nlogox")
                .unwrap()
                .model()
                .unwrap(),
            "a.nlogox"
        );
    }

    #[test]
    fn engine_kind_round_trips() {
        let mut p = project();
        assert_eq!(p.engine_kind().unwrap(), None);
        p.set_engine_kind(Some(EngineKind::Native));
        assert!(p.to_toml().contains(
            "[engine]
kind = \"native\""
        ));
        let again = Project::parse(p.dir(), &p.to_toml()).unwrap();
        assert_eq!(again.engine_kind().unwrap(), Some(EngineKind::Native));
        p.set_engine_kind(None);
        assert_eq!(p.engine_kind().unwrap(), None);
        assert!(!p.to_toml().contains("[engine]"));
        let bad = Project::parse(
            p.dir(),
            "[project]
model = \"m.nlogox\"
[engine]
kind = \"gpu\"
",
        )
        .unwrap();
        assert!(bad.engine_kind().is_err());
    }

    #[test]
    fn machine_code_round_trips() {
        let mut p = project();
        assert_eq!(p.engine_jit().unwrap(), None);
        p.set_engine_jit(Some(true));
        assert!(p.to_toml().contains(
            "[engine]
jit = true"
        ));
        let again = Project::parse(p.dir(), &p.to_toml()).unwrap();
        assert_eq!(again.engine_jit().unwrap(), Some(true));
        p.set_engine_jit(None);
        assert_eq!(p.engine_jit().unwrap(), None);
        assert!(!p.to_toml().contains("[engine]"));
        let bad = Project::parse(
            p.dir(),
            "[project]
model = \"m.nlogox\"
[engine]
jit = \"on\"
",
        )
        .unwrap();
        assert!(bad.engine_jit().is_err());
    }

    #[test]
    fn parallel_mode_and_gpu_round_trip() {
        let mut p = project();
        assert_eq!(p.engine_parallel().unwrap(), None);
        assert_eq!(p.engine_gpu().unwrap(), None);
        p.set_engine_kind(Some(EngineKind::Native));
        p.set_engine_parallel(Some(ParallelSetting::Fast));
        p.set_engine_gpu(Some(true));
        assert!(p.to_toml().contains(
            "[engine]
kind = \"native\"
parallel = \"fast\"
gpu = true"
        ));
        let again = Project::parse(p.dir(), &p.to_toml()).unwrap();
        assert_eq!(
            again.engine_parallel().unwrap(),
            Some(ParallelSetting::Fast)
        );
        assert_eq!(again.engine_gpu().unwrap(), Some(true));
        // Removing one key keeps the others; removing all removes the table.
        p.set_engine_parallel(None);
        assert_eq!(p.engine_parallel().unwrap(), None);
        assert_eq!(p.engine_kind().unwrap(), Some(EngineKind::Native));
        p.set_engine_kind(None);
        p.set_engine_gpu(None);
        assert!(!p.to_toml().contains("[engine]"));
        for bad in ["parallel = \"yes\"", "parallel = 8", "gpu = \"on\""] {
            let bad = Project::parse(
                p.dir(),
                &format!("[project]\nmodel = \"m.nlogox\"\n[engine]\n{bad}\n"),
            )
            .unwrap();
            assert!(bad.engine_parallel().is_err() || bad.engine_gpu().is_err());
        }
    }

    #[test]
    fn ids() {
        let mut p = project();
        assert_eq!(p.id(), None);
        let (id, created) = p.ensure_id().unwrap();
        assert!(created && id.len() == 32);
        assert_eq!(p.ensure_id().unwrap(), (id.clone(), false));
        assert!(p.to_toml().contains(&format!("id = \"{id}\"")));
        let a = Project::new("x", "m.nlogox").unwrap().id().unwrap();
        let b = Project::new("x", "m.nlogox").unwrap().id().unwrap();
        assert_ne!(a, b);
    }

    #[test]
    fn rejects_bad_values() {
        let bad = |text: &str| Project::parse("p", text).unwrap_err().to_string();
        assert!(bad("").contains("project.model"));
        assert!(bad("[project]\nmodel = 3").contains("must be a string"));
        assert!(bad("[project]\nmodel = \"../m.nlogox\"").contains("relative path"));
        assert!(bad("[project]\nmodel = \"C:/m.nlogox\"").contains("relative path"));
        assert!(bad("[project]\nmodel = \"a\\\\m.nlogox\"").contains("relative path"));
        assert!(
            bad("[project]\nmodel = \"m.nlogox\"\n[[files]]\npath = \"x\"\nrole = \"data\"")
                .contains("must be input, output, code or config")
        );
        assert!(
            bad("[project]\nmodel = \"m.nlogox\"\n[secrets]\nrequired = [\"MY-KEY\"]")
                .contains("not an environment variable name")
        );
        assert!(bad("[project\n").contains("not valid TOML"));
    }
}
