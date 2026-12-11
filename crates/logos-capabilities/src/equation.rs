//! Equations in the model's own code (`equation.*`): "Use in my code..." of the Module Library's
//! equation pages.
//!
//! Three kinds (`EquationKind`). The landscape (patch-layer) equations, described below, are
//! written here. The reporter and page-only equations are data in `equations/catalog.jsonl`, with
//! their plain NetLogo in `equations/nls` (`REPORTER_LIBRARY`): applying a reporter copies its
//! library file beside the model and adds the include, and nothing else; a page-only one is shown
//! as code to copy. `tests/equation_reporters.rs` checks every reporter against NetLogo 7.0.4's
//! bits (`equations/golden`, `tools/equations/golden.py`).
//!
//! For the landscape equations:
//!
//! Only plain NetLogo is ever inserted, never `landscape:*` primitives, so that NetLogo 7.0.4 and
//! Logos run the same code and give the same numbers (`tools/landscape/equations_nls_check.py`
//! records the check, to the bit). Applying an equation does these things as one undo step:
//!
//! 1. adds the library's `.nls` file to the model's `__includes` (`terrain.nls` first, then
//!    `equations.nls`), and copies the file beside the model unchanged;
//! 2. declares the result's patch variable (if the model has not);
//! 3. appends one `update-<result>` procedure to the model's code;
//! 4. optionally calls it at the end of `setup`.
//!
//! The mechanism is the environmental modules' (`ecology.apply`): a preview that edits a copy and
//! reports the change, an apply through the host's model edit (one undo step), the `.nls` written
//! beside the model, and names checked against the model's own. Undo takes the include, the
//! variable, the procedure and its call out together; the copied file stays, as `ecology.nls` does.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use logos_nlogox::Nlogox;
use logos_project::{FileEntry, Project, Role};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::behavior::{AddedFile, ModelParam};
use crate::edit::Change;
use crate::names::{self, NameMap};
use crate::{CallError, Capability, Category, Context, Entry, ErrorKind, Preview, entry};

/// `landscape/nls/terrain.nls`, as the library has it.
pub const TERRAIN_NLS: &str = include_str!("../../../landscape/nls/terrain.nls");
/// `landscape/nls/equations.nls`.
pub const EQUATIONS_NLS: &str = include_str!("../../../landscape/nls/equations.nls");
/// `landscape/nls/wind-erosion.nls`.
pub const WIND_EROSION_NLS: &str = include_str!("../../../landscape/nls/wind-erosion.nls");
/// The `update-<result>` procedures of the seven terrain and equation modules.
const UPDATE_PROCEDURES: &str =
    include_str!("../../../corpus/landscape/equations/update-procedures.nls");
/// The wind step's procedure.
const UPDATE_WIND: &str =
    include_str!("../../../corpus/landscape/equations/update-wind-erosion.nls");

/// The library files the equations need, by the name they have beside the model.
const LIBRARY: [(&str, &str); 3] = [
    ("terrain.nls", TERRAIN_NLS),
    ("equations.nls", EQUATIONS_NLS),
    ("wind-erosion.nls", WIND_EROSION_NLS),
];

/// The reporter equations' library files (`equations/nls`), by the name they have beside the
/// model. The files are registered ahead of their equations, so a session adding an equation
/// only appends to a file and adds a line to `equations/catalog.jsonl`; a new file needs one line
/// here.
pub const REPORTER_LIBRARY: [(&str, &str); 9] = [
    (
        "eq-archaeology.nls",
        include_str!("../../../equations/nls/eq-archaeology.nls"),
    ),
    (
        "eq-ecology.nls",
        include_str!("../../../equations/nls/eq-ecology.nls"),
    ),
    (
        "eq-memetics.nls",
        include_str!("../../../equations/nls/eq-memetics.nls"),
    ),
    (
        "eq-economics.nls",
        include_str!("../../../equations/nls/eq-economics.nls"),
    ),
    (
        "eq-networks.nls",
        include_str!("../../../equations/nls/eq-networks.nls"),
    ),
    (
        "eq-physics.nls",
        include_str!("../../../equations/nls/eq-physics.nls"),
    ),
    (
        "eq-biomedicine.nls",
        include_str!("../../../equations/nls/eq-biomedicine.nls"),
    ),
    (
        "eq-evolution.nls",
        include_str!("../../../equations/nls/eq-evolution.nls"),
    ),
    (
        "eq-sociology.nls",
        include_str!("../../../equations/nls/eq-sociology.nls"),
    ),
];

/// `equations/catalog.jsonl`: the reporter and page-only equations.
pub const CATALOG_JSONL: &str = include_str!("../../../equations/catalog.jsonl");

/// The entries of a catalog in JSON Lines: one object per line; blank lines and lines starting
/// with `#` are skipped. An error names the line.
pub fn parse_catalog(text: &str) -> Result<Vec<LibraryEntry>, String> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        out.push(
            serde_json::from_str(line)
                .map_err(|e| format!("equations/catalog.jsonl line {}: {e}", i + 1))?,
        );
    }
    Ok(out)
}

fn library_text(file: &str) -> &'static str {
    LIBRARY
        .iter()
        .chain(REPORTER_LIBRARY.iter())
        .find(|(n, _)| *n == file)
        .map(|(_, t)| *t)
        .unwrap_or("")
}

// ============================================================================
// The catalog
// ============================================================================

struct Var {
    name: &'static str,
    description: &'static str,
    unit: &'static str,
}

struct Arg {
    name: &'static str,
    description: &'static str,
    unit: &'static str,
    /// What the procedure is given when the user does not say: only where a convention exists.
    default: Option<&'static str>,
}

struct Eq {
    id: &'static str,
    label: &'static str,
    description: &'static str,
    reference: &'static str,
    /// The library files, in the order they are included.
    files: &'static [&'static str],
    procedure: &'static str,
    result: Var,
    inputs: &'static [Var],
    arguments: &'static [Arg],
    /// Where the procedure's text is.
    source: &'static str,
}

const CELL: Arg = Arg {
    name: "cell-size",
    description: "The width of one patch",
    unit: "m",
    default: None,
};

const START_PATCHES: Arg = Arg {
    name: "start-patches",
    description: "The patches the search starts from, as an agentset",
    unit: "patches",
    default: None,
};

const ELEVATION: Var = Var {
    name: "elevation",
    description: "Elevation of each patch",
    unit: "m",
};

static EQUATIONS: [Eq; 8] = [
    Eq {
        id: "slope",
        label: "Slope",
        description: "The steepness of the ground at each patch, from the eight neighbors.",
        reference: "Horn 1981",
        files: &["terrain.nls"],
        procedure: "update-slope",
        result: Var {
            name: "slope",
            description: "Slope of each patch",
            unit: "degrees",
        },
        inputs: &[ELEVATION],
        arguments: &[CELL],
        source: UPDATE_PROCEDURES,
    },
    Eq {
        id: "hillshade",
        label: "Hillshade",
        description: "How brightly the sun lights each patch, for a sun at a heading and height.",
        reference: "Horn 1981",
        files: &["terrain.nls"],
        procedure: "update-hillshade",
        result: Var {
            name: "relief",
            description: "Brightness of each patch, 0 (dark) to 255",
            unit: "0 to 255",
        },
        inputs: &[ELEVATION],
        arguments: &[
            CELL,
            Arg {
                name: "azimuth",
                description: "The heading the sun is in, clockwise from north",
                unit: "degrees",
                default: Some("315"),
            },
            Arg {
                name: "altitude",
                description: "The sun's height above the horizon",
                unit: "degrees",
                default: Some("45"),
            },
        ],
        source: UPDATE_PROCEDURES,
    },
    Eq {
        id: "flow-accumulation",
        label: "Flow accumulation (single direction)",
        description: "How many patches drain through each patch, each patch sending its water to its steepest downhill neighbor.",
        reference: "O'Callaghan and Mark 1984",
        files: &["terrain.nls"],
        procedure: "update-flow-accumulation",
        result: Var {
            name: "flow-accumulation",
            description: "Patches whose water passes through each patch, itself included",
            unit: "patches",
        },
        inputs: &[ELEVATION],
        arguments: &[CELL],
        source: UPDATE_PROCEDURES,
    },
    Eq {
        id: "cost-distance",
        label: "Cost distance",
        description: "The least total cost of getting to each patch from the nearest start patch.",
        reference: "Dijkstra 1959",
        files: &["terrain.nls"],
        procedure: "update-cost-distance",
        result: Var {
            name: "travel-cost",
            description: "Least accumulated cost of reaching each patch",
            unit: "cost",
        },
        inputs: &[Var {
            name: "cost-per-meter",
            description: "The cost of crossing each patch, per meter",
            unit: "cost per m",
        }],
        arguments: &[CELL, START_PATCHES],
        source: UPDATE_PROCEDURES,
    },
    Eq {
        id: "wetness-index",
        label: "Topographic wetness index",
        description: "How much water tends to collect at each patch: ln (a / tan slope), from flow accumulation and slope.",
        reference: "Beven and Kirkby 1979",
        files: &["terrain.nls", "equations.nls"],
        procedure: "update-wetness-index",
        result: Var {
            name: "wetness-index",
            description: "Wetness index of each patch",
            unit: "ln (m)",
        },
        inputs: &[
            Var {
                name: "flow-accumulation",
                description: "Patches draining through each patch",
                unit: "patches",
            },
            Var {
                name: "slope",
                description: "Slope of each patch",
                unit: "degrees",
            },
        ],
        arguments: &[CELL],
        source: UPDATE_PROCEDURES,
    },
    Eq {
        id: "hillslope-diffusion",
        label: "Hillslope diffusion (soil creep)",
        description: "The change in elevation of each patch from one step of soil creep, as linear diffusion. The step must be short enough to be stable: kappa x dt / cell size squared at most 0.25.",
        reference: "Culling 1960",
        files: &["terrain.nls", "equations.nls"],
        procedure: "update-hillslope-diffusion",
        result: Var {
            name: "elevation-change",
            description: "The change in elevation from one step; the model adds it to its elevation",
            unit: "m",
        },
        inputs: &[ELEVATION],
        arguments: &[
            CELL,
            Arg {
                name: "kappa",
                description: "The diffusivity of the soil",
                unit: "m2 per year",
                default: None,
            },
            Arg {
                name: "dt",
                description: "The length of the step",
                unit: "years",
                default: None,
            },
        ],
        source: UPDATE_PROCEDURES,
    },
    Eq {
        id: "walking-time",
        label: "Walking time",
        description: "The least time to walk to each patch from the nearest start patch, at Tobler's walking speed for the slope of each step.",
        reference: "Tobler 1993; Dijkstra 1959",
        files: &["terrain.nls", "equations.nls"],
        procedure: "update-walking-time",
        result: Var {
            name: "walking-seconds",
            description: "Least time to walk to each patch",
            unit: "seconds",
        },
        inputs: &[ELEVATION],
        arguments: &[CELL, START_PATCHES],
        source: UPDATE_PROCEDURES,
    },
    Eq {
        id: "wind-erosion",
        label: "Wind erosion (one heading)",
        description: "The soil each patch loses to the wind from one heading, carried along the wind from patch to patch; call it for each heading of the period.",
        reference: "Fryrear and others 1998 (RWEQ)",
        files: &["wind-erosion.nls"],
        procedure: "update-wind-erosion",
        result: Var {
            name: "soil-loss",
            description: "Net soil lost by each patch (what the model sets to 0 at the start of a period; each call adds to it)",
            unit: "kg per m2",
        },
        inputs: &[Var {
            name: "wind-product",
            description: "RWEQ's x = WF EF SCF K' COG of each patch for the period; the model fills it in with landscape-wind-product",
            unit: "kg per m",
        }],
        arguments: &[
            CELL,
            Arg {
                name: "wind-from",
                description: "The heading the wind blows from: 0, 45, ..., 315",
                unit: "degrees",
                default: None,
            },
            Arg {
                name: "share",
                description: "This heading's share of the period's wind, 0 to 1",
                unit: "fraction",
                default: None,
            },
        ],
        source: UPDATE_WIND,
    },
];

/// The equations the Module Library lists but cannot be put in code, and why.
const UNAVAILABLE: [(&str, &str, &str); 4] = [
    (
        "stream-power",
        "Stream power erosion",
        "Its plain NetLogo exists only inside erosion.nls's whole erosion year; it is not yet available as a single equation. Coming soon.",
    ),
    (
        "usped",
        "USPED (unit stream power erosion and deposition)",
        "No plain NetLogo yet: erosion.nls has the routing and the divergence but not the law. Coming soon.",
    ),
    (
        "viewshed",
        "Viewshed",
        "No plain NetLogo yet, and it would be very slow in NetLogo. Coming soon.",
    ),
    (
        "flow-accumulation-other",
        "Flow accumulation (multiple direction and least-cost)",
        "The plain NetLogo for these is only inside erosion.nls. Single-direction flow accumulation can be used now. Coming soon.",
    ),
];

fn equation(id: &str) -> Option<&'static Eq> {
    EQUATIONS.iter().find(|e| e.id.eq_ignore_ascii_case(id))
}

fn is_library_file(file: &str) -> bool {
    LIBRARY
        .iter()
        .chain(REPORTER_LIBRARY.iter())
        .any(|(n, _)| *n == file)
}

/// What kind of equation it is, and so what "Use in my code" does with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum EquationKind {
    /// Reads patch variables and writes one through an `update-<result>` procedure.
    PatchLayer,
    /// A library reporter: numbers (or a list, or an agentset) in, a number or a list out. Apply
    /// copies its library file and adds the include; the model calls it where it wants.
    Reporter,
    /// No Apply: the page shows the code to copy.
    PageOnly,
}

/// How far the equation's formula has been checked against its source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum CheckStatus {
    /// Read in a primary source, and a second read agreed.
    Checked,
    /// Not checked: shown labeled as a draft.
    Draft,
    /// The code comes from a showcase model or a Logos library, as it runs there.
    FromShowcase,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct VarDescriptor {
    /// The patch variable's default name in the inserted code.
    pub name: String,
    pub description: String,
    pub unit: String,
}

fn number_type() -> String {
    "number".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ArgDescriptor {
    pub name: String,
    pub description: String,
    pub unit: String,
    /// What the call gets when the user gives nothing; `None`: the user must give it.
    pub default: Option<String>,
    /// `number`, `list` (of numbers), `agentset`, `string` or `boolean`.
    #[serde(default = "number_type")]
    pub value_type: String,
}

/// What a reporter reports.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ReturnsDescriptor {
    pub name: String,
    pub description: String,
    pub unit: String,
    /// `number` or `list`.
    #[serde(default = "number_type")]
    pub value_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EquationDescriptor {
    /// The equation's id: the landscape equations (`slope`, `hillshade`, ...) and the entries of
    /// `equations/catalog.jsonl`.
    pub id: String,
    pub label: String,
    pub description: String,
    pub reference: String,
    pub kind: EquationKind,
    /// The subject the list groups it under (the first of `subjects`).
    pub subject: String,
    /// Every subject it is listed under.
    pub subjects: Vec<String>,
    /// The heading inside a subject.
    pub topic: String,
    pub status: CheckStatus,
    /// One line: what was read and where, or which showcase file the code comes from.
    pub evidence: String,
    /// The source as recorded, if any.
    pub source: Option<String>,
    /// False for the equations that cannot be put in code yet.
    pub available: bool,
    /// Why, for an unavailable one.
    pub unavailable_reason: Option<String>,
    /// The library files the code includes, in this order (`requiresFiles`, then `libraryFile`).
    pub files: Vec<String>,
    /// The library file with the equation's code (none for page-only ones).
    pub library_file: Option<String>,
    /// The files included before `libraryFile`.
    pub requires_files: Vec<String>,
    /// A patch-layer equation's procedure ("" for the others).
    pub procedure: String,
    /// A reporter equation's reporter.
    pub reporter: Option<String>,
    /// The patch variable a patch-layer procedure writes.
    pub result: Option<VarDescriptor>,
    /// The patch variables a patch-layer procedure reads.
    pub inputs: Vec<VarDescriptor>,
    /// What the procedure or reporter is given, in call order.
    pub arguments: Vec<ArgDescriptor>,
    /// What a reporter reports.
    pub returns: Option<ReturnsDescriptor>,
    /// How a model calls a reporter: its name and its arguments' names.
    pub call_template: Option<String>,
    /// A reporter's text in its library file, or a page-only equation's code to copy.
    pub code: Option<String>,
    /// The reporter draws random numbers (the draw order is in its comment).
    pub uses_random: bool,
    /// The line the page shows under the code.
    pub same_numbers: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EquationCatalog {
    pub equations: Vec<EquationDescriptor>,
}

const SAME_NUMBERS: &str = "Plain NetLogo only: NetLogo 7.0.4 and Logos run the same code and give the same numbers, bit for bit.";

/// The subject the landscape equations are listed under.
const LANDSCAPE_SUBJECT: &str = "Earth science";
const LANDSCAPE_EVIDENCE: &str = "Plain NetLogo from the landscape library, the same to the bit in NetLogo 7.0.4 and Logos (tools/landscape/equations_nls_check.py); its formula's source has not been checked against the literature.";

fn landscape_topic(id: &str) -> &'static str {
    match id {
        "slope" | "hillshade" | "viewshed" => "Terrain",
        "flow-accumulation" | "wetness-index" | "flow-accumulation-other" => "Hydrology",
        "cost-distance" | "walking-time" => "Movement",
        _ => "Erosion",
    }
}

/// One entry of `equations/catalog.jsonl`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct LibraryEntry {
    pub id: String,
    pub label: String,
    pub description: String,
    #[serde(default)]
    pub reference: String,
    pub kind: EquationKind,
    pub subject: String,
    pub subjects: Vec<String>,
    pub topic: String,
    pub status: CheckStatus,
    pub evidence: String,
    pub source: Option<String>,
    #[serde(default)]
    pub library_file: Option<String>,
    #[serde(default)]
    pub requires_files: Vec<String>,
    #[serde(default)]
    pub reporter: Option<String>,
    #[serde(default)]
    pub arguments: Vec<ArgDescriptor>,
    #[serde(default)]
    pub returns: Option<ReturnsDescriptor>,
    #[serde(default)]
    pub uses_random: bool,
    #[serde(default)]
    pub same_numbers: Option<String>,
    /// A page-only equation's code.
    #[serde(default)]
    pub code: Option<String>,
}

impl LibraryEntry {
    /// The files to include, in order.
    pub fn files(&self) -> Vec<String> {
        let mut out = self.requires_files.clone();
        out.extend(self.library_file.clone());
        out
    }

    fn reporter_name(&self) -> &str {
        self.reporter.as_deref().unwrap_or("")
    }

    /// The reporter's text in its library file, comments above it included.
    pub fn reporter_code(&self) -> String {
        match (&self.library_file, &self.reporter) {
            (Some(f), Some(r)) => procedure_source(library_text(f), r),
            _ => String::new(),
        }
    }
}

/// The entries of `equations/catalog.jsonl`. The file is part of the program (built in), so a
/// line that does not parse, a catalog with no entries, or an id used twice (or used by a
/// landscape equation), for example after a bad merge, stops the program at the first use instead
/// of listing no reporters or the wrong one; the unit tests find it first.
pub fn library_entries() -> &'static [LibraryEntry] {
    static ENTRIES: std::sync::OnceLock<Vec<LibraryEntry>> = std::sync::OnceLock::new();
    ENTRIES.get_or_init(|| load_catalog(CATALOG_JSONL).unwrap_or_else(|e| panic!("{e}")))
}

/// `parse_catalog`, then the checks a catalog must pass to be used at all: at least one entry,
/// and no id twice, in any case, nor equal to a landscape equation's id.
pub fn load_catalog(text: &str) -> Result<Vec<LibraryEntry>, String> {
    let entries = parse_catalog(text)?;
    if entries.is_empty() {
        return Err(
            "equations/catalog.jsonl has no entries (every line is blank or a comment)".into(),
        );
    }
    let mut ids: BTreeSet<String> = EQUATIONS.iter().map(|e| e.id.to_owned()).collect();
    ids.extend(UNAVAILABLE.iter().map(|(id, _, _)| (*id).to_owned()));
    for e in &entries {
        if !ids.insert(e.id.to_ascii_lowercase()) {
            return Err(format!(
                "equations/catalog.jsonl: the id {} is used twice (or by a landscape equation)",
                e.id
            ));
        }
    }
    Ok(entries)
}

fn library_entry(id: &str) -> Option<&'static LibraryEntry> {
    library_entries()
        .iter()
        .find(|e| e.id.eq_ignore_ascii_case(id))
}

/// Everything wrong with `equations/catalog.jsonl` and the library files, for the tests.
pub fn catalog_problems() -> Vec<String> {
    let mut out = Vec::new();
    let entries = match load_catalog(CATALOG_JSONL) {
        Ok(e) => e,
        Err(e) => return vec![e],
    };
    let mut ids: BTreeSet<String> = EQUATIONS.iter().map(|e| e.id.to_owned()).collect();
    ids.extend(UNAVAILABLE.iter().map(|(id, _, _)| (*id).to_owned()));
    let types = ["number", "list", "agentset", "string", "boolean"];
    for e in &entries {
        let id = &e.id;
        if !ids.insert(id.to_ascii_lowercase()) {
            out.push(format!("{id}: the id is used twice"));
        }
        if !valid_name(id) || id.to_ascii_lowercase() != *id {
            out.push(format!("{id}: not a kebab-case id"));
        }
        if e.subjects.first() != Some(&e.subject) {
            out.push(format!("{id}: subjects[0] is not subject"));
        }
        if e.evidence.trim().is_empty() {
            out.push(format!("{id}: no evidence"));
        }
        if e.status == CheckStatus::Checked
            && e.source.as_deref().is_none_or(|s| s.trim().is_empty())
        {
            out.push(format!("{id}: `checked` needs the source that was read"));
        }
        for a in &e.arguments {
            if !types.contains(&a.value_type.as_str()) {
                out.push(format!(
                    "{id}: argument {} has type {}",
                    a.name, a.value_type
                ));
            }
        }
        match e.kind {
            EquationKind::PatchLayer => out.push(format!(
                "{id}: patch-layer equations are written in equation.rs, not the catalog"
            )),
            EquationKind::PageOnly => {
                if e.code.as_deref().is_none_or(|c| c.trim().is_empty()) {
                    out.push(format!("{id}: a page-only equation needs its code"));
                }
                if e.reporter.is_some() || e.library_file.is_some() {
                    out.push(format!(
                        "{id}: a page-only equation has no reporter or file"
                    ));
                }
            }
            EquationKind::Reporter => {
                if e.code.is_some() {
                    out.push(format!(
                        "{id}: a reporter's code is read from its library file, not the catalog"
                    ));
                }
                let Some(file) = &e.library_file else {
                    out.push(format!("{id}: no libraryFile"));
                    continue;
                };
                for f in e.files() {
                    if !is_library_file(&f) {
                        out.push(format!("{id}: {f} is not registered (REPORTER_LIBRARY)"));
                    }
                }
                let Some(reporter) = &e.reporter else {
                    out.push(format!("{id}: no reporter"));
                    continue;
                };
                if e.returns.is_none() {
                    out.push(format!("{id}: no returns"));
                }
                let draws = draws_random_numbers(library_text(file), reporter);
                if draws != e.uses_random {
                    out.push(format!(
                        "{id}: usesRandom is {} but {reporter} {} (it or a procedure it calls uses {})",
                        e.uses_random,
                        if draws { "draws random numbers" } else { "draws none" },
                        RANDOM_WORDS.join(", ")
                    ));
                }
                let s = logos_syntax::structure_of([library_text(file)]);
                match s
                    .procedures
                    .iter()
                    .find(|p| p.0.eq_ignore_ascii_case(reporter))
                {
                    None => out.push(format!("{id}: {file} has no {reporter}")),
                    Some((_, is_reporter, params)) => {
                        if !is_reporter {
                            out.push(format!("{id}: {reporter} is not a to-report"));
                        }
                        let names: Vec<String> = e
                            .arguments
                            .iter()
                            .map(|a| a.name.to_ascii_lowercase())
                            .collect();
                        let params: Vec<String> =
                            params.iter().map(|p| p.to_ascii_lowercase()).collect();
                        if names != params {
                            out.push(format!(
                                "{id}: arguments {names:?} are not {reporter}'s {params:?}"
                            ));
                        }
                    }
                }
            }
        }
    }
    // Library files only grow by appended procedures: a procedure defined twice,
    // in one file or in two, is a bad merge.
    let mut seen: BTreeMap<String, &str> = BTreeMap::new();
    for (file, text) in REPORTER_LIBRARY {
        for p in logos_syntax::structure_of([text]).procedures {
            let name = p.0.to_ascii_lowercase();
            if let Some(first) = seen.insert(name.clone(), file) {
                out.push(format!("{name} is defined in {first} and again in {file}"));
            }
        }
    }
    out
}

/// The words that draw from the random number generator: the random primitives, the agentset
/// primitives that visit agents in random order or break ties at random (`ask` and `of` on an
/// agentset shuffle it; on one agent they draw nothing, but the check cannot tell the two apart,
/// so it errs toward "draws"), and the primitives that make turtles with a random color and
/// heading (`crt`, `sprout`; `create-<breed>` and `sprout-<breed>` are caught by their prefix).
/// `hatch` copies its parent and `create-ordered-turtles` spaces the headings: neither draws.
const RANDOM_WORDS: [&str; 25] = [
    "create-turtles",
    "crt",
    "sprout",
    "random",
    "random-float",
    "random-normal",
    "random-exponential",
    "random-gamma",
    "random-poisson",
    "random-xcor",
    "random-ycor",
    "random-pxcor",
    "random-pycor",
    "one-of",
    "n-of",
    "up-to-n-of",
    "shuffle",
    "ask",
    "of",
    "max-one-of",
    "min-one-of",
    "max-n-of",
    "min-n-of",
    "with-max",
    "with-min",
];

/// The code words of `text` (comments and strings left out), lower case.
fn code_words(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in text.lines() {
        let mut code = String::new();
        let mut in_string = false;
        for c in line.chars() {
            match c {
                '"' => in_string = !in_string,
                ';' if !in_string => break,
                _ if in_string => {}
                _ => code.push(c),
            }
        }
        out.extend(
            code.split(|c: char| c.is_whitespace() || "[]()".contains(c))
                .filter(|w| !w.is_empty())
                .map(str::to_ascii_lowercase),
        );
    }
    out
}

/// `create-<breed>` or `sprout-<breed>`: new turtles of a breed, with a random color and heading
/// (`create-link...` and `create-ordered-...` draw none).
fn makes_turtles(word: &str) -> bool {
    word.starts_with("sprout-")
        || (word.starts_with("create-")
            && !word.starts_with("create-link")
            && !word.starts_with("create-ordered-"))
}

/// Whether `reporter` in `file_text`, or a procedure of the file it calls, uses a word of
/// `RANDOM_WORDS` or makes turtles of a breed.
fn draws_random_numbers(file_text: &str, reporter: &str) -> bool {
    let procedures: BTreeSet<String> = logos_syntax::structure_of([file_text])
        .procedures
        .iter()
        .map(|p| p.0.to_ascii_lowercase())
        .collect();
    let mut todo = vec![reporter.to_ascii_lowercase()];
    let mut done: BTreeSet<String> = BTreeSet::new();
    while let Some(name) = todo.pop() {
        if !done.insert(name.clone()) {
            continue;
        }
        let words = code_words(&procedure_source(file_text, &name));
        if RANDOM_WORDS.iter().any(|w| words.contains(*w)) || words.iter().any(|w| makes_turtles(w))
        {
            return true;
        }
        todo.extend(words.into_iter().filter(|w| procedures.contains(w)));
    }
    false
}

fn var_desc(v: &Var) -> VarDescriptor {
    VarDescriptor {
        name: v.name.into(),
        description: v.description.into(),
        unit: v.unit.into(),
    }
}

/// The expression given for argument `name` (any case), when it is not blank.
fn given_value<'a>(given: &'a BTreeMap<String, String>, name: &str) -> Option<&'a str> {
    given
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.trim())
        .filter(|s| !s.is_empty())
}

/// `reporter a b c`: each argument's NetLogo expression where one is given (as `call_argument`
/// writes it), else (with `fill_defaults`, the call a preview or apply shows) its default, else its
/// name (the catalog's template).
fn call_template(
    e: &LibraryEntry,
    given: &BTreeMap<String, String>,
    fill_defaults: bool,
) -> String {
    let mut parts = vec![e.reporter_name().to_owned()];
    for a in &e.arguments {
        let expr = given_value(given, &a.name)
            .map(str::to_owned)
            .or_else(|| a.default.clone().filter(|_| fill_defaults))
            .unwrap_or_else(|| a.name.clone());
        parts.push(call_argument(&expr));
    }
    parts.join(" ")
}

/// One argument as it goes into a call: an expression of more than one token in parentheses
/// (`count turtles`, `[x] of turtle 0`, `(a) + (b)`); one token, or one bracketed or
/// parenthesized whole (`[1 2 3]`, `(count turtles)`), as it is. `tools/equations/golden.py` and
/// `tests/equation_reporters.rs` use the same rule.
pub fn call_argument(expr: &str) -> String {
    let expr = expr.trim();
    if !expr.contains(char::is_whitespace) || enclosed(expr) {
        expr.to_owned()
    } else {
        format!("({expr})")
    }
}

/// `expr` is one bracketed or parenthesized whole: its first bracket closes at its last character.
fn enclosed(expr: &str) -> bool {
    let b = expr.as_bytes();
    let close = match b.first() {
        Some(b'(') => b')',
        Some(b'[') => b']',
        _ => return false,
    };
    let mut depth = 0i32;
    let mut in_string = false;
    for (i, &c) in b.iter().enumerate() {
        match c {
            b'"' => in_string = !in_string,
            _ if in_string => {}
            b'(' | b'[' => depth += 1,
            b')' | b']' => {
                depth -= 1;
                if depth == 0 {
                    return i == b.len() - 1 && c == close;
                }
            }
            _ => {}
        }
    }
    false
}

fn library_descriptor(e: &LibraryEntry) -> EquationDescriptor {
    let reporter = e.kind == EquationKind::Reporter;
    EquationDescriptor {
        id: e.id.clone(),
        label: e.label.clone(),
        description: e.description.clone(),
        reference: e.reference.clone(),
        kind: e.kind,
        subject: e.subject.clone(),
        subjects: e.subjects.clone(),
        topic: e.topic.clone(),
        status: e.status,
        evidence: e.evidence.clone(),
        source: e.source.clone(),
        available: true,
        unavailable_reason: None,
        files: e.files(),
        library_file: e.library_file.clone(),
        requires_files: e.requires_files.clone(),
        procedure: String::new(),
        reporter: e.reporter.clone(),
        result: None,
        inputs: Vec::new(),
        arguments: e.arguments.clone(),
        returns: e.returns.clone(),
        call_template: reporter.then(|| call_template(e, &BTreeMap::new(), false)),
        code: if reporter {
            Some(e.reporter_code())
        } else {
            e.code.clone()
        },
        uses_random: e.uses_random,
        same_numbers: e
            .same_numbers
            .clone()
            .unwrap_or_else(|| SAME_NUMBERS.into()),
    }
}

pub fn catalog() -> EquationCatalog {
    let landscape = |id: &str| (LANDSCAPE_SUBJECT.to_owned(), landscape_topic(id).to_owned());
    let mut equations: Vec<EquationDescriptor> = EQUATIONS
        .iter()
        .map(|e| {
            let (subject, topic) = landscape(e.id);
            EquationDescriptor {
                id: e.id.into(),
                label: e.label.into(),
                description: e.description.into(),
                reference: e.reference.into(),
                kind: EquationKind::PatchLayer,
                subjects: vec![subject.clone()],
                subject,
                topic,
                status: CheckStatus::FromShowcase,
                evidence: LANDSCAPE_EVIDENCE.into(),
                source: None,
                available: true,
                unavailable_reason: None,
                files: e.files.iter().map(|f| (*f).into()).collect(),
                library_file: e.files.last().map(|f| (*f).into()),
                requires_files: e.files[..e.files.len().saturating_sub(1)]
                    .iter()
                    .map(|f| (*f).into())
                    .collect(),
                procedure: e.procedure.into(),
                reporter: None,
                result: Some(var_desc(&e.result)),
                inputs: e.inputs.iter().map(var_desc).collect(),
                arguments: e
                    .arguments
                    .iter()
                    .map(|a| ArgDescriptor {
                        name: a.name.into(),
                        description: a.description.into(),
                        unit: a.unit.into(),
                        default: a.default.map(Into::into),
                        value_type: if a.unit == "patches" {
                            "agentset"
                        } else {
                            "number"
                        }
                        .into(),
                    })
                    .collect(),
                returns: None,
                call_template: None,
                code: None,
                uses_random: false,
                same_numbers: SAME_NUMBERS.into(),
            }
        })
        .collect();
    equations.extend(UNAVAILABLE.iter().map(|(id, label, why)| {
        let (subject, topic) = landscape(id);
        EquationDescriptor {
            id: (*id).into(),
            label: (*label).into(),
            description: String::new(),
            reference: String::new(),
            kind: EquationKind::PatchLayer,
            subjects: vec![subject.clone()],
            subject,
            topic,
            status: CheckStatus::Draft,
            evidence: "Not in plain NetLogo yet.".into(),
            source: None,
            available: false,
            unavailable_reason: Some((*why).into()),
            files: Vec::new(),
            library_file: None,
            requires_files: Vec::new(),
            procedure: String::new(),
            reporter: None,
            result: None,
            inputs: Vec::new(),
            arguments: Vec::new(),
            returns: None,
            call_template: None,
            code: None,
            uses_random: false,
            same_numbers: String::new(),
        }
    }));
    equations.extend(library_entries().iter().map(library_descriptor));
    EquationCatalog { equations }
}

// ============================================================================
// The procedure's text
// ============================================================================

/// Whether `line` is the header of procedure `name`: `to` or `to-report` in any case, indented or
/// not, then the name, ended by a space, `[` or the end of the line (`to-report f[ a ]`).
fn header_names(line: &str, name: &str) -> bool {
    let l = line.trim_start();
    let Some(rest) = ["to-report", "to"].iter().find_map(|kw| {
        l.get(..kw.len())
            .filter(|p| p.eq_ignore_ascii_case(kw))
            .map(|_| &l[kw.len()..])
    }) else {
        return false;
    };
    if !rest.starts_with(char::is_whitespace) {
        return false;
    }
    let w = rest.trim_start();
    let end = w
        .find(|c: char| c.is_whitespace() || c == '[')
        .unwrap_or(w.len());
    !w.is_empty() && w[..end].eq_ignore_ascii_case(name)
}

/// The comment lines above `to <name>` (or `to-report <name>`), the procedure and its `end`, from
/// a file of procedures.
fn procedure_source(source: &str, name: &str) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let Some(at) = lines.iter().position(|l| header_names(l, name)) else {
        return String::new();
    };
    let mut start = at;
    while start > 0 && lines[start - 1].trim_start().starts_with(';') {
        start -= 1;
    }
    // A comment block above that belongs to the file (separated by a blank line) is not taken.
    let end = lines[at..]
        .iter()
        .position(|l| l.trim().eq_ignore_ascii_case("end"))
        .map_or(lines.len() - 1, |i| at + i);
    let mut out = lines[start..=end].join("\n");
    out.push('\n');
    out
}

/// `text` with `map`'s names renamed in the code only, never in comments.
fn rename_code(text: &str, map: &NameMap) -> String {
    if map.is_identity() {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        match line.find(';') {
            Some(i) => {
                out.push_str(&map.apply(&line[..i]));
                out.push_str(&line[i..]);
            }
            None => out.push_str(&map.apply(line)),
        }
    }
    out
}

// ============================================================================
// Names and the model
// ============================================================================

fn invalid(msg: impl Into<String>) -> CallError {
    CallError::new(ErrorKind::InvalidParams, msg.into())
}

fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_?".contains(c))
        && !s
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit() || c == '-')
}

/// The file name of an `__includes` entry (`../x/terrain.nls` is `terrain.nls`), lower case.
fn include_file(entry: &str) -> String {
    entry
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(entry)
        .to_ascii_lowercase()
}

fn included_files(code: &str) -> Vec<String> {
    logos_syntax::structure_of([code])
        .includes
        .iter()
        .map(|i| include_file(i))
        .collect()
}

fn interface_names(model: &Nlogox) -> Vec<String> {
    model
        .typed_widgets()
        .iter()
        .filter_map(|w| w.data.variable().map(str::to_owned))
        .collect()
}

fn normalized(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// What the file beside the model is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum FileStatus {
    /// Not there: applying copies it.
    Absent,
    /// There and the same as the library's.
    Same,
    /// A different file of that name: applying stops.
    Different,
    /// The model includes it from another folder; nothing is copied.
    IncludedElsewhere,
}

fn file_status(dir: &Path, name: &str, code: &str) -> FileStatus {
    let beside = dir.join(name);
    if let Ok(text) = std::fs::read_to_string(&beside) {
        return if normalized(&text) == normalized(library_text(name)) {
            FileStatus::Same
        } else {
            FileStatus::Different
        };
    }
    let includes = logos_syntax::structure_of([code]).includes;
    if includes
        .iter()
        .any(|i| include_file(i) == name && i.to_ascii_lowercase() != name)
    {
        FileStatus::IncludedElsewhere
    } else {
        FileStatus::Absent
    }
}

/// How the model's code includes a library file of the reporter library.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Inclusion {
    /// No `__includes` entry has the file's name.
    No,
    /// Every entry of that name, read from beside the model (relative paths follow the entry),
    /// is the library's own file.
    Library,
    /// An entry of that name is a different file: it may lack the reporter.
    Other(String),
    /// An entry of that name names no file.
    Missing(String),
}

fn inclusion(dir: &Path, code: &str, file: &str) -> Inclusion {
    let entries: Vec<String> = logos_syntax::structure_of([code])
        .includes
        .into_iter()
        .filter(|i| include_file(i) == file)
        .collect();
    if entries.is_empty() {
        return Inclusion::No;
    }
    for raw in entries {
        match std::fs::read_to_string(dir.join(&raw)) {
            Ok(t) if normalized(&t) == normalized(library_text(file)) => {}
            Ok(_) => return Inclusion::Other(raw),
            Err(_) => return Inclusion::Missing(raw),
        }
    }
    Inclusion::Library
}

// ============================================================================
// Parameters, the plan and its checks
// ============================================================================

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct EquationParams {
    pub model: Option<String>,
    /// The equation's id (`equation.list`).
    pub equation: String,
    /// The model's patch variable for each input, by the input's default name; an input not
    /// named here is read from the patch variable of its default name.
    pub inputs: BTreeMap<String, String>,
    /// The patch variable the result is written to (default: the equation's).
    pub result: Option<String>,
    /// The procedure's name (default: the equation's `update-...`).
    pub procedure: Option<String>,
    /// NetLogo expressions for the procedure's arguments, by argument name, used where the
    /// procedure is called.
    pub arguments: BTreeMap<String, String>,
    /// Call the procedure at the end of `setup` (before `reset-ticks`), with the arguments.
    pub call_in_setup: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FilePlan {
    pub name: String,
    pub status: FileStatus,
    /// `copy` (applying writes it), `keep` (it is already there) or `none`.
    pub action: String,
}

/// What applying would do, checked.
struct Plan {
    label: String,
    kind: EquationKind,
    /// The procedure (patch-layer) or the reporter.
    procedure: String,
    result: String,
    /// The procedure's text as it goes into the code; a reporter's text as it is in its file
    /// (shown, not inserted).
    text: String,
    /// The library files to include, in order, that the model does not include yet.
    to_include: Vec<String>,
    declare_result: bool,
    call: Option<String>,
    /// How the model calls a reporter.
    call_template: Option<String>,
    files: Vec<FilePlan>,
    notes: Vec<String>,
}

impl Plan {
    /// Applying changes the model's code (a reporter whose file is included already does not).
    fn changes_code(&self) -> bool {
        self.kind == EquationKind::PatchLayer || !self.to_include.is_empty()
    }
}

fn setup_call(procedure: &str, eq: &Eq, params: &EquationParams) -> Result<String, CallError> {
    let mut parts = vec![procedure.to_owned()];
    for a in eq.arguments {
        let expr = params
            .arguments
            .get(a.name)
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .or_else(|| a.default.map(Into::into))
            .ok_or_else(|| {
                invalid(format!(
                    "Calling {procedure} in setup needs a value for {} ({}, {}).",
                    a.name,
                    a.description.to_ascii_lowercase(),
                    a.unit
                ))
            })?;
        parts.push(if expr.contains(' ') {
            format!("({expr})")
        } else {
            expr
        });
    }
    Ok(parts.join(" "))
}

/// Where a name the model uses is defined: the model's code or one of the files it includes.
fn defined_in(name: &str, code: &str, beside: &[(String, String)]) -> String {
    let defines = |text: &str| {
        let s = logos_syntax::structure_of([text]);
        s.procedures.iter().any(|p| p.0.eq_ignore_ascii_case(name))
            || s.globals.iter().any(|g| g.eq_ignore_ascii_case(name))
            || s.breeds.iter().any(|b| {
                b.name.eq_ignore_ascii_case(name)
                    || b.singular
                        .as_deref()
                        .is_some_and(|x| x.eq_ignore_ascii_case(name))
                    || b.owns.iter().any(|o| o.eq_ignore_ascii_case(name))
            })
            || s.turtles_own
                .iter()
                .chain(&s.patches_own)
                .chain(&s.links_own)
                .any(|v| v.eq_ignore_ascii_case(name))
    };
    if !defines(code)
        && let Some((file, _)) = beside.iter().find(|(_, t)| defines(t))
    {
        return format!(" (in {file})");
    }
    String::new()
}

/// The plan for a reporter equation of `equations/catalog.jsonl`: its library files copied and
/// included; nothing else in the model's code changes.
fn plan_library(
    dir: &Path,
    model: &Nlogox,
    params: &EquationParams,
    e: &'static LibraryEntry,
) -> Result<Plan, CallError> {
    if e.kind != EquationKind::Reporter {
        return Err(invalid(format!(
            "{} is shown as code only: copy it into your model.",
            e.label
        )));
    }
    let named = |s: &Option<String>| s.as_deref().is_some_and(|s| !s.trim().is_empty());
    if !params.inputs.is_empty() || named(&params.result) || named(&params.procedure) {
        return Err(invalid(format!(
            "{} is a reporter: it has no inputs, result or procedure to name. Give only its arguments ({}).",
            e.label,
            e.arguments
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    if let Some(k) = params
        .arguments
        .keys()
        .find(|k| !e.arguments.iter().any(|a| a.name.eq_ignore_ascii_case(k)))
    {
        return Err(invalid(format!(
            "{} has no argument `{k}`; its arguments are {}.",
            e.label,
            e.arguments
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    let template = call_template(e, &params.arguments, true);
    if params.call_in_setup {
        return Err(invalid(format!(
            "{} is a reporter: a model uses the number it reports, so it cannot be called on its own from setup. Turn off \"call it from setup\" and put `{template}` where the model needs the number.",
            e.label
        )));
    }
    let code = model.code().map_err(|e| CallError::failed(e.to_string()))?;
    let globals = interface_names(model);
    let mine: Vec<String> = e.files();
    // The other files the model includes, read from beside it (behavior.nls, ecology.nls, the
    // landscape library ...): a name defined there is taken too.
    let mut beside: Vec<(String, String)> = Vec::new();
    for raw in logos_syntax::structure_of([code.as_str()]).includes {
        let file = include_file(&raw);
        if mine.contains(&file) {
            continue;
        }
        let text = std::fs::read_to_string(dir.join(&raw))
            .ok()
            .or_else(|| is_library_file(&file).then(|| library_text(&file).to_owned()));
        if let Some(text) = text {
            beside.push((file, text));
        }
    }
    let other_texts: Vec<String> = beside.iter().map(|(_, t)| t.clone()).collect();
    let taken = names::model_names(model, &other_texts, &BTreeSet::new());

    let mut to_include = Vec::new();
    let mut files = Vec::new();
    let mut notes = Vec::new();
    let mut lib_names: BTreeSet<String> = BTreeSet::new();
    for file in &mine {
        let status = file_status(dir, file, &code);
        if status == FileStatus::Different {
            return Err(invalid(format!(
                "A different file named {file} is already beside the model. Move or rename it, or use the library's copy, then apply again."
            )));
        }
        let included = match inclusion(dir, &code, file) {
            Inclusion::No => false,
            Inclusion::Library => true,
            Inclusion::Other(raw) => {
                return Err(invalid(format!(
                    "The model includes {raw}, which is not the library's {file}: it may not define {} as the library does. Remove that include, or put the library's copy there, then apply again.",
                    e.reporter_name()
                )));
            }
            Inclusion::Missing(raw) => {
                return Err(invalid(format!(
                    "The model includes {raw}, but there is no such file. Remove that include, then apply again to copy the library's {file} beside the model."
                )));
            }
        };
        if !included {
            to_include.push(file.clone());
            let text = library_text(file);
            let s = logos_syntax::structure_of([text]);
            lib_names.extend(s.procedures.iter().map(|p| p.0.to_ascii_lowercase()));
            lib_names.extend(s.globals.iter().map(|g| g.to_ascii_lowercase()));
            let (_, renamed) = names::avoid_local_clashes(text, &code, &other_texts, &globals);
            if let Some(r) = renamed.first() {
                return Err(invalid(format!(
                    "{file} uses `{}` for a local variable in `{}`, and the model uses that name too. {file} is copied unchanged, so rename `{}` in the model, then apply again.",
                    r.from, r.procedure, r.from
                )));
            }
        }
        files.push(FilePlan {
            name: file.clone(),
            status,
            // Copied only when its include is added in the same edit.
            action: match (status, included) {
                (FileStatus::Absent, false) => "copy",
                (FileStatus::Same, _) => "keep",
                _ => "none",
            }
            .into(),
        });
    }
    let clash: Vec<&String> = lib_names.iter().filter(|n| taken.contains(*n)).collect();
    if let Some(first) = clash.first() {
        return Err(invalid(format!(
            "The model already uses {}{} that {} defines. Rename {} in the model, then apply again.",
            clash
                .iter()
                .take(3)
                .map(|n| format!("`{n}`"))
                .collect::<Vec<_>>()
                .join(", "),
            defined_in(first, &code, &beside),
            to_include.join(" and "),
            if clash.len() == 1 { "it" } else { "them" },
        )));
    }
    // An argument with no default must be given, so the call shown is one the model can use.
    let missing: Vec<&str> = e
        .arguments
        .iter()
        .filter(|a| a.default.is_none() && given_value(&params.arguments, &a.name).is_none())
        .map(|a| a.name.as_str())
        .collect();
    if !missing.is_empty() {
        return Err(invalid(format!(
            "Give {} a value: {} no starting value.",
            missing.join(", "),
            if missing.len() == 1 {
                "it has"
            } else {
                "they have"
            }
        )));
    }
    if to_include.is_empty() {
        notes.push(format!(
            "{} is already in the code: the model includes {}.",
            e.label,
            mine.join(" and ")
        ));
    }
    Ok(Plan {
        label: e.label.clone(),
        kind: EquationKind::Reporter,
        procedure: e.reporter_name().to_owned(),
        result: String::new(),
        text: e.reporter_code(),
        to_include,
        declare_result: false,
        call: None,
        call_template: Some(template),
        files,
        notes,
    })
}

fn plan(dir: &Path, model: &Nlogox, params: &EquationParams) -> Result<Plan, CallError> {
    let id = params.equation.trim();
    let Some(eq) = equation(id) else {
        if let Some(e) = library_entry(id) {
            return plan_library(dir, model, params, e);
        }
        if let Some((_, label, why)) = UNAVAILABLE
            .iter()
            .find(|(i, _, _)| i.eq_ignore_ascii_case(id))
        {
            return Err(invalid(format!("{label} cannot be put in code yet. {why}")));
        }
        return Err(invalid(format!(
            "No equation named `{id}` (equation.list)."
        )));
    };
    let code = model.code().map_err(|e| CallError::failed(e.to_string()))?;
    let structure = logos_syntax::structure_of([code.as_str()]);
    let patch_vars: BTreeSet<String> = structure
        .patches_own
        .iter()
        .map(|v| v.to_ascii_lowercase())
        .collect();
    let mut taken = names::model_names(model, &[], &BTreeSet::new());
    // The library files the model includes already are ours: their names are not clashes.
    let includes = included_files(&code);
    let mut ours: BTreeSet<String> = BTreeSet::new();
    let mut others: Vec<String> = Vec::new();
    for name in &includes {
        if let Some((n, text)) = LIBRARY.iter().find(|(n, _)| n == name) {
            let s = logos_syntax::structure_of([*text]);
            ours.extend(s.procedures.iter().map(|p| p.0.to_ascii_lowercase()));
            ours.extend(s.globals.iter().map(|g| g.to_ascii_lowercase()));
            others.push((*text).to_owned());
            let _ = n;
        }
    }
    taken.retain(|n| !ours.contains(n));
    let globals = interface_names(model);

    // The variables.
    let mut renames: Vec<(String, String)> = Vec::new();
    for input in eq.inputs {
        let chosen = params
            .inputs
            .get(input.name)
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| input.name.to_owned());
        if !valid_name(&chosen) {
            return Err(invalid(format!(
                "`{chosen}` is not a NetLogo variable name."
            )));
        }
        if !patch_vars.contains(&chosen) {
            return Err(invalid(format!(
                "{} reads the patch variable `{chosen}` ({}, {}), and the model has no patch variable of that name. Declare it in patches-own and fill it, or choose the model's own variable for it.",
                eq.label,
                input.description.to_ascii_lowercase(),
                input.unit
            )));
        }
        renames.push((input.name.to_owned(), chosen));
    }
    let result = params
        .result
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| eq.result.name.to_owned());
    if !valid_name(&result) {
        return Err(invalid(format!(
            "`{result}` is not a NetLogo variable name."
        )));
    }
    let declare_result = !patch_vars.contains(&result);
    if declare_result && taken.contains(&result) {
        return Err(invalid(format!(
            "The model already uses the name `{result}` for something that is not a patch variable, so the result cannot go there. Choose another name for the result."
        )));
    }
    if renames.iter().any(|(_, c)| *c == result) {
        return Err(invalid(format!(
            "The result `{result}` is also an input: it would write over what it reads. Choose another name for the result."
        )));
    }
    renames.push((eq.result.name.to_owned(), result.clone()));

    let procedure = params
        .procedure
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| eq.procedure.to_owned());
    if !valid_name(&procedure) {
        return Err(invalid(format!(
            "`{procedure}` is not a NetLogo procedure name."
        )));
    }
    if taken.contains(&procedure) || procedure == result {
        return Err(invalid(format!(
            "The model already uses the name `{procedure}`{}. Choose another name for the procedure.",
            if structure
                .procedures
                .iter()
                .any(|p| p.0.eq_ignore_ascii_case(&procedure))
            {
                " for a procedure (is this equation already in the code?)"
            } else {
                ""
            }
        )));
    }
    renames.push((eq.procedure.to_owned(), procedure.clone()));

    // The library files, their include order and the files beside the model.
    let mut to_include = Vec::new();
    let mut files = Vec::new();
    let mut notes = Vec::new();
    let mut lib_names: BTreeSet<String> = BTreeSet::new();
    for &file in eq.files {
        let status = file_status(dir, file, &code);
        if status == FileStatus::Different {
            return Err(invalid(format!(
                "A different file named {file} is already beside the model. Move or rename it, or use the library's copy, then apply again."
            )));
        }
        let included = includes.iter().any(|i| i == file);
        if !included {
            to_include.push(file);
            let text = library_text(file);
            let s = logos_syntax::structure_of([text]);
            lib_names.extend(s.procedures.iter().map(|p| p.0.to_ascii_lowercase()));
            lib_names.extend(s.globals.iter().map(|g| g.to_ascii_lowercase()));
            let (_, renamed) = {
                let (t, r) = names::avoid_local_clashes(text, &code, &others, &globals);
                (t, r)
            };
            if let Some(r) = renamed.first() {
                return Err(invalid(format!(
                    "{file} uses `{}` for a local variable in `{}`, and the model uses that name too. {file} is copied unchanged, so rename `{}` in the model, then apply again.",
                    r.from, r.procedure, r.from
                )));
            }
        }
        files.push(FilePlan {
            name: file.into(),
            status,
            action: match (status, included) {
                (FileStatus::Absent, _) => "copy",
                (FileStatus::Same, _) => "keep",
                _ => "none",
            }
            .into(),
        });
    }
    let clash: Vec<&String> = lib_names.iter().filter(|n| taken.contains(*n)).collect();
    if !clash.is_empty() {
        return Err(invalid(format!(
            "The model already uses {} that {} defines. Rename {} in the model, then apply again.",
            clash
                .iter()
                .take(3)
                .map(|n| format!("`{n}`"))
                .collect::<Vec<_>>()
                .join(", "),
            eq.files.join(" and "),
            if clash.len() == 1 { "it" } else { "them" },
        )));
    }
    // terrain.nls comes first.
    let pos = |f: &str| includes.iter().position(|i| i == f);
    if let (Some(e), t) = (pos("equations.nls"), pos("terrain.nls"))
        && eq.files.contains(&"equations.nls")
        && t.is_none_or(|t| t > e)
    {
        return Err(invalid(
            "The model includes equations.nls before terrain.nls, or without it. terrain.nls must be included first: reorder __includes, then apply again.",
        ));
    }

    // The text, with the model's names and locals that do not clash.
    let source = procedure_source(eq.source, eq.procedure);
    if source.is_empty() {
        return Err(CallError::failed(format!(
            "The library has no procedure {} (corpus/landscape/equations).",
            eq.procedure
        )));
    }
    let map = NameMap::from_pairs(renames);
    let mut text = rename_code(&source, &map);
    let mut with_vars = code.clone();
    if declare_result {
        with_vars =
            crate::behavior::ensure_breed_and_own(&with_vars, "patches", "patch", &[&result]);
    }
    let mut lib_texts = others.clone();
    lib_texts.extend(to_include.iter().map(|f| library_text(f).to_owned()));
    let (fixed, locals) = names::avoid_local_clashes(&text, &with_vars, &lib_texts, &globals);
    if !locals.is_empty() {
        notes.push(format!(
            "Renamed in the procedure because the model uses the names: {}.",
            locals
                .iter()
                .map(|r| format!("{} to {}", r.from, r.to))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    text = fixed;
    let call = if params.call_in_setup {
        if !structure
            .procedures
            .iter()
            .any(|p| p.0.eq_ignore_ascii_case("setup"))
        {
            return Err(invalid(
                "The model has no setup procedure to call it from. Turn off \"call it from setup\" and call the procedure where it belongs.",
            ));
        }
        Some(setup_call(&procedure, eq, params)?)
    } else {
        None
    };
    Ok(Plan {
        label: eq.label.into(),
        kind: EquationKind::PatchLayer,
        procedure,
        result,
        text,
        to_include: to_include.into_iter().map(String::from).collect(),
        declare_result,
        call,
        call_template: None,
        files,
        notes,
    })
}

/// `code` with `line` added to procedure `setup`, before `reset-ticks` if it has one, else at the
/// end. `None` when `setup` is written on one line.
fn add_setup_call(code: &str, line: &str) -> Option<String> {
    let procs: Vec<(String, std::ops::Range<usize>)> = logos_syntax::parse(code)
        .source_file()
        .procedures()
        .filter_map(|p| Some((p.name()?.text().to_ascii_lowercase(), p.span())))
        .collect();
    let (_, span) = procs.into_iter().find(|(n, _)| n == "setup")?;
    let text = &code[span.clone()];
    let mut starts = vec![0usize];
    starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
    if starts.last() == Some(&text.len()) {
        starts.pop();
    }
    if starts.len() < 2 {
        return None;
    }
    let line_at = |i: usize| {
        let end = text[starts[i]..]
            .find('\n')
            .map_or(text.len(), |e| starts[i] + e);
        &text[starts[i]..end]
    };
    let indent = (1..starts.len())
        .map(line_at)
        .find(|l| !l.trim().is_empty() && !l.trim().eq_ignore_ascii_case("end"))
        .map(|l| l[..l.len() - l.trim_start().len()].to_owned())
        .unwrap_or_else(|| "  ".into());
    let last = starts.len() - 1;
    let at = (1..starts.len())
        .find(|&i| {
            line_at(i)
                .split(';')
                .next()
                .unwrap_or("")
                .split_whitespace()
                .next()
                .is_some_and(|w| w.eq_ignore_ascii_case("reset-ticks"))
        })
        .map_or(starts[last], |i| starts[i]);
    let mut out = String::with_capacity(code.len() + line.len() + 8);
    out.push_str(&code[..span.start + at]);
    out.push_str(&indent);
    out.push_str(line);
    out.push('\n');
    out.push_str(&code[span.start + at..]);
    Some(out)
}

/// The model's code with the equation in it.
fn insert(code: &str, plan: &Plan) -> Result<String, CallError> {
    let mut out = code.to_owned();
    for file in &plan.to_include {
        out = crate::behavior::add_nls_include(&out, file);
    }
    if plan.kind != EquationKind::PatchLayer {
        // A reporter's library file is included; the model calls it where it wants.
        return Ok(out);
    }
    if plan.declare_result {
        out = crate::behavior::ensure_breed_and_own(&out, "patches", "patch", &[&plan.result]);
    }
    let mut body = out.trim_end().to_owned();
    body.push_str("\n\n");
    body.push_str(plan.text.trim_end());
    body.push('\n');
    if let Some(call) = &plan.call {
        body = add_setup_call(&body, call).ok_or_else(|| {
            invalid(format!(
                "The model's setup procedure is written on one line; add this to it yourself: {call}"
            ))
        })?;
    }
    Ok(body)
}

fn apply_to_model(model: &mut Nlogox, plan: &Plan) -> Result<(), CallError> {
    let code = model.code().map_err(|e| CallError::failed(e.to_string()))?;
    let after = insert(&code, plan)?;
    model
        .set_code(&after)
        .map_err(|e| CallError::failed(e.to_string()))
}

/// The library files beside the model after applying: `wrote` for those applying copies (only
/// when the edit adds their include), not for those already there.
fn planned_files(plan: &Plan) -> Vec<AddedFile> {
    plan.files
        .iter()
        .filter(|f| f.action != "none")
        .map(|f| AddedFile {
            name: f.name.clone(),
            wrote: f.action == "copy" && plan.changes_code(),
        })
        .collect()
}

/// Copies the files `planned_files` marks `wrote` beside the model, unchanged. If one cannot be
/// written, the ones written before it are removed again.
fn copy_files(dir: &Path, files: &[AddedFile]) -> Result<(), CallError> {
    let mut done: Vec<&AddedFile> = Vec::new();
    for f in files.iter().filter(|f| f.wrote) {
        let path = dir.join(&f.name);
        let tmp = path.with_extension("logos-tmp");
        let written =
            std::fs::write(&tmp, library_text(&f.name)).and_then(|_| std::fs::rename(&tmp, &path));
        if let Err(e) = written {
            let _ = std::fs::remove_file(&tmp);
            remove_copies(dir, &done);
            return Err(CallError::failed(format!("{}: {e}", path.display())));
        }
        done.push(f);
    }
    Ok(())
}

/// Removes copies `copy_files` wrote (the edit they belonged to failed).
fn remove_copies(dir: &Path, files: &[&AddedFile]) {
    for f in files.iter().filter(|f| f.wrote) {
        let _ = std::fs::remove_file(dir.join(&f.name));
    }
}

/// Records the copied files in `logos.toml` when the folder is a Logos project.
fn register_copies(dir: &Path, kind: EquationKind, files: &[AddedFile]) {
    if !dir.join(logos_project::PROJECT_FILE).is_file() {
        return;
    }
    let Ok(mut proj) = Project::open(dir) else {
        return;
    };
    for f in files.iter().filter(|f| f.wrote) {
        let mut entry = FileEntry::new(&f.name, Role::Code);
        entry.language = Some("netlogo".into());
        entry.description = Some(
            if kind == EquationKind::PatchLayer {
                "Landscape library (plain NetLogo 7.0.4)"
            } else {
                "Equation library (plain NetLogo 7.0.4)"
            }
            .into(),
        );
        let _ = proj.set_file(&entry);
    }
    let _ = proj.save();
}

// ============================================================================
// State
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct InputState {
    pub name: String,
    /// Whether the model has a patch variable of that name.
    pub found: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EquationStatus {
    pub id: String,
    pub kind: EquationKind,
    pub available: bool,
    /// Patch-layer: the model has a procedure of the equation's default name. Reporter: the model
    /// includes its library file. Page-only: always false.
    pub applied: bool,
    /// The procedure (patch-layer) or the reporter.
    pub procedure: String,
    pub inputs: Vec<InputState>,
    pub result: String,
    /// The result's patch variable is declared.
    pub result_declared: bool,
    /// Whether the model's code calls the procedure (or uses the reporter) anywhere.
    pub called: bool,
    pub files: Vec<FilePlan>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EquationState {
    pub equations: Vec<EquationStatus>,
    /// The model's patch variables, to choose inputs from.
    pub patch_variables: Vec<String>,
    /// The model has a `setup` procedure to call from.
    pub has_setup: bool,
}

pub fn read_state(model_path: &Path, model_text: &str) -> Result<EquationState, CallError> {
    let dir = model_path.parent().unwrap_or(Path::new("."));
    let n = Nlogox::parse(model_text).map_err(|e| CallError::failed(e.to_string()))?;
    let code = n.code().map_err(|e| CallError::failed(e.to_string()))?;
    let s = logos_syntax::structure_of([code.as_str()]);
    let patch_vars: BTreeSet<String> = s
        .patches_own
        .iter()
        .map(|v| v.to_ascii_lowercase())
        .collect();
    let includes = included_files(&code);
    let lower = code.to_ascii_lowercase();
    let words: BTreeSet<&str> = lower
        .split(|c: char| c.is_whitespace() || "[]()".contains(c))
        .filter(|w| !w.is_empty())
        .collect();
    let file_plans = |files: &[&str]| -> Vec<FilePlan> {
        files
            .iter()
            .map(|f| {
                let status = file_status(dir, f, &code);
                FilePlan {
                    name: (*f).into(),
                    status,
                    action: if includes.iter().any(|i| i == f) {
                        "none"
                    } else {
                        match status {
                            FileStatus::Absent => "copy",
                            FileStatus::Same => "keep",
                            _ => "none",
                        }
                    }
                    .into(),
                }
            })
            .collect()
    };
    let mut equations: Vec<EquationStatus> = EQUATIONS
        .iter()
        .map(|e| {
            let applied = s
                .procedures
                .iter()
                .any(|p| p.0.eq_ignore_ascii_case(e.procedure));
            EquationStatus {
                id: e.id.into(),
                kind: EquationKind::PatchLayer,
                available: true,
                applied,
                procedure: e.procedure.into(),
                inputs: e
                    .inputs
                    .iter()
                    .map(|i| InputState {
                        name: i.name.into(),
                        found: patch_vars.contains(i.name),
                    })
                    .collect(),
                result: e.result.name.into(),
                result_declared: patch_vars.contains(e.result.name),
                called: applied && lower.matches(e.procedure).count() > 1,
                files: file_plans(e.files),
            }
        })
        .collect();
    equations.extend(library_entries().iter().map(|e| {
        let files = e.files();
        let names: Vec<&str> = files.iter().map(String::as_str).collect();
        let reporter = e.reporter_name().to_ascii_lowercase();
        EquationStatus {
            id: e.id.clone(),
            kind: e.kind,
            available: true,
            // Applied: every file it needs is included, and is the library's own.
            applied: e.kind == EquationKind::Reporter
                && !files.is_empty()
                && files
                    .iter()
                    .all(|f| inclusion(dir, &code, f) == Inclusion::Library),
            procedure: e.reporter_name().to_owned(),
            inputs: Vec::new(),
            result: String::new(),
            result_declared: false,
            called: !reporter.is_empty() && words.contains(reporter.as_str()),
            files: file_plans(&names),
        }
    }));
    Ok(EquationState {
        equations,
        patch_variables: s
            .patches_own
            .iter()
            .map(|v| v.to_ascii_lowercase())
            .collect(),
        has_setup: s
            .procedures
            .iter()
            .any(|p| p.0.eq_ignore_ascii_case("setup")),
    })
}

// ============================================================================
// Preview and apply, for the app and the capabilities
// ============================================================================

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EquationPreview {
    pub summary: String,
    pub kind: EquationKind,
    /// The procedure as it goes into the model's code; a reporter's text in its library file.
    pub procedure_text: String,
    /// The procedure (patch-layer) or the reporter.
    pub procedure: String,
    /// The line added to `setup`, if any.
    pub setup_call: Option<String>,
    /// How the model calls a reporter, with the arguments given.
    pub call_template: Option<String>,
    /// The patch variable added to `patches-own` (none if the model has it).
    pub added_variables: Vec<String>,
    /// The library files: copied beside the model, kept, or included from elsewhere.
    pub files: Vec<FilePlan>,
    pub notes: Vec<String>,
    /// The line shown under the code.
    pub same_numbers: String,
    pub change: Change,
}

fn summary_of(plan: &Plan) -> String {
    if !plan.changes_code() {
        format!("{} is already in the code", plan.label)
    } else if plan.kind == EquationKind::Reporter {
        format!(
            "Use {} in the model's code ({})",
            plan.label, plan.procedure
        )
    } else {
        format!(
            "Use {} in the model's code as {}",
            plan.label, plan.procedure
        )
    }
}

fn same_numbers_of(plan: &Plan) -> String {
    library_entries()
        .iter()
        .find(|e| e.kind == plan.kind && e.reporter_name() == plan.procedure)
        .and_then(|e| e.same_numbers.clone())
        .unwrap_or_else(|| SAME_NUMBERS.into())
}

/// What applying would do to the model whose path and text are given, without doing it.
pub fn preview_for(
    model_path: &Path,
    model_text: &str,
    params: &EquationParams,
) -> Result<EquationPreview, CallError> {
    let dir = model_path.parent().unwrap_or(Path::new("."));
    let mut n = Nlogox::parse(model_text).map_err(|e| CallError::failed(e.to_string()))?;
    let plan = plan(dir, &n, params)?;
    if plan.changes_code() {
        apply_to_model(&mut n, &plan)?;
    }
    let summary = summary_of(&plan);
    Ok(EquationPreview {
        change: Change::between(model_path, summary.clone(), model_text, n.text()),
        summary,
        kind: plan.kind,
        procedure_text: plan.text.clone(),
        procedure: plan.procedure.clone(),
        setup_call: plan.call.clone(),
        call_template: plan.call_template.clone(),
        added_variables: if plan.declare_result {
            vec![plan.result.clone()]
        } else {
            Vec::new()
        },
        files: plan.files.clone(),
        notes: plan.notes.clone(),
        same_numbers: same_numbers_of(&plan),
    })
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EquationApplyOutput {
    pub kind: EquationKind,
    pub files: Vec<AddedFile>,
    pub procedure: String,
    pub added_variables: Vec<String>,
    pub setup_call: Option<String>,
    /// How the model calls a reporter, with the arguments given.
    pub call_template: Option<String>,
    pub notes: Vec<String>,
    pub state: EquationState,
    pub change: Change,
    pub summary: String,
}

/// The checked plan for an apply, for a host that makes the edit as one undo step: `run` copies
/// the files beside the model and makes the edit together. The app uses this; the capability does
/// the same.
pub struct Prepared {
    plan: Plan,
    dir: std::path::PathBuf,
    pub summary: String,
    /// The library files beside the model after the apply (`wrote`: copied by it).
    pub files: Vec<AddedFile>,
}

impl Prepared {
    /// Applies: when there is code to change, copies the library files beside the model, then
    /// runs `edit` (the host's undo step, which calls `Prepared::edit`); if the edit fails, the
    /// copies are removed again and nothing stays written. When there is nothing to change
    /// (the reporter's files are included already) nothing is written and `edit` is not run:
    /// `Ok(None)`. Undo afterwards removes the include; the copied files stay beside the model.
    pub fn run<T, E>(
        &self,
        edit: impl FnOnce() -> Result<T, E>,
        to_err: impl FnOnce(CallError) -> E,
    ) -> Result<Option<T>, E> {
        if !self.changes_code() {
            return Ok(None);
        }
        copy_files(&self.dir, &self.files).map_err(to_err)?;
        match edit() {
            Ok(v) => {
                register_copies(&self.dir, self.plan.kind, &self.files);
                Ok(Some(v))
            }
            Err(e) => {
                remove_copies(&self.dir, &self.files.iter().collect::<Vec<_>>());
                Err(e)
            }
        }
    }

    /// Edits `model` in place (the host's one undo step).
    pub fn edit(&self, model: &mut Nlogox) -> Result<String, CallError> {
        apply_to_model(model, &self.plan)?;
        Ok(self.summary.clone())
    }

    /// False when there is nothing to edit (a reporter whose library file the model includes
    /// already): the host makes no undo step then.
    pub fn changes_code(&self) -> bool {
        self.plan.changes_code()
    }

    pub fn kind(&self) -> EquationKind {
        self.plan.kind
    }

    pub fn procedure(&self) -> &str {
        &self.plan.procedure
    }

    pub fn added_variables(&self) -> Vec<String> {
        if self.plan.declare_result {
            vec![self.plan.result.clone()]
        } else {
            Vec::new()
        }
    }

    pub fn setup_call(&self) -> Option<String> {
        self.plan.call.clone()
    }

    pub fn call_template(&self) -> Option<String> {
        self.plan.call_template.clone()
    }

    pub fn notes(&self) -> Vec<String> {
        self.plan.notes.clone()
    }
}

/// Checks the plan against the model. Nothing is written: `Prepared::run` writes the files with
/// the edit.
pub fn prepare(
    model_path: &Path,
    model_text: &str,
    params: &EquationParams,
) -> Result<Prepared, CallError> {
    let dir = model_path.parent().unwrap_or(Path::new("."));
    let n = Nlogox::parse(model_text).map_err(|e| CallError::failed(e.to_string()))?;
    let plan = plan(dir, &n, params)?;
    // The edit must work on this text before anything is written.
    let mut copy = n;
    apply_to_model(&mut copy, &plan)?;
    Ok(Prepared {
        summary: summary_of(&plan),
        files: planned_files(&plan),
        dir: dir.to_path_buf(),
        plan,
    })
}

// ============================================================================
// Capabilities (`equation.list`, `equation.read`, `equation.preview`, `equation.apply`)
// ============================================================================

pub(crate) fn entries() -> Vec<Entry> {
    vec![
        entry::<EquationList>(),
        entry::<EquationRead>(),
        entry::<EquationPreviewCap>(),
        entry::<EquationApply>(),
    ]
}

pub struct EquationList;

impl Capability for EquationList {
    const NAME: &'static str = "equation.list";
    const DESCRIPTION: &'static str = "List the equations that can be put in a model's code, by subject and topic, with each one's kind (patch-layer, reporter or page-only), check status, evidence and source: the landscape equations (slope, hillshade, flow accumulation, cost distance, wetness index, hillslope diffusion, walking time, wind erosion) with their inputs, result and arguments; the library reporters with their arguments, what they report and how to call them; the page-only ones with their code; and the equations that cannot be put in code yet, with the reason.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = crate::behavior::EmptyParams;
    type Output = EquationCatalog;

    fn call(_cx: &Context, _params: Self::Params) -> Result<Self::Output, CallError> {
        Ok(catalog())
    }
}

pub struct EquationRead;

impl Capability for EquationRead {
    const NAME: &'static str = "equation.read";
    const DESCRIPTION: &'static str = "Read which equations the model's code already has, whether its patch variables and the library files they need are there, and the files beside the model.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = ModelParam;
    type Output = EquationState;

    fn call(cx: &Context, params: Self::Params) -> Result<Self::Output, CallError> {
        let (path, n) = crate::behavior::load_model(cx, params.model.as_deref())?;
        read_state(&path, n.text())
    }
}

pub struct EquationPreviewCap;

impl Capability for EquationPreviewCap {
    const NAME: &'static str = "equation.preview";
    const DESCRIPTION: &'static str = "Show what putting an equation in the model's code would change, without changing anything: for a landscape (patch-layer) equation the include, the result's patch variable, the update procedure and an optional call in setup; for a reporter equation the include and the call to use.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = EquationParams;
    type Output = EquationPreview;

    fn call(cx: &Context, params: Self::Params) -> Result<Self::Output, CallError> {
        let (path, n) = crate::behavior::load_model(cx, params.model.as_deref())?;
        preview_for(&path, n.text(), &params)
    }
}

pub struct EquationApply;

impl Capability for EquationApply {
    const NAME: &'static str = "equation.apply";
    const DESCRIPTION: &'static str = "Put an equation in the model's code as plain NetLogo, as one undo step. A landscape (patch-layer) equation: copy the library file beside the model, add its include, declare the result's patch variable and add one update procedure (optionally called at the end of setup). A reporter equation: copy its library file beside the model and add the include; the model calls the reporter where it needs the number (callTemplate). Page-only equations cannot be applied.";
    const CATEGORIES: &'static [Category] = &[Category::Edit];
    type Params = EquationParams;
    type Output = EquationApplyOutput;

    fn summary(params: &Self::Params) -> String {
        match (equation(&params.equation), library_entry(&params.equation)) {
            (Some(e), _) => format!("Use {} in the model's code", e.label),
            (None, Some(e)) => format!("Use {} in the model's code", e.label),
            _ => "Use an equation in the model's code".into(),
        }
    }

    fn preview(cx: &Context, params: &Self::Params) -> Result<Preview, CallError> {
        let (path, n) = crate::behavior::load_model(cx, params.model.as_deref())?;
        let p = preview_for(&path, n.text(), params)?;
        Ok(Preview {
            summary: p.summary,
            change: Some(p.change),
        })
    }

    fn call(cx: &Context, params: Self::Params) -> Result<Self::Output, CallError> {
        let (path, current) = crate::behavior::load_model(cx, params.model.as_deref())?;
        let prepared = prepare(&path, current.text(), &params)?;
        let actor = cx.session.actor.label();
        let (before, after) = prepared
            .run(
                || cx.host.edit_model(&path, &actor, &mut |n| prepared.edit(n)),
                |e| e,
            )?
            .unwrap_or_else(|| (current.text().to_owned(), current.text().to_owned()));
        let change = Change::between(&path, prepared.summary.clone(), &before, &after);
        Ok(EquationApplyOutput {
            kind: prepared.kind(),
            files: prepared.files.clone(),
            procedure: prepared.procedure().to_owned(),
            added_variables: prepared.added_variables(),
            setup_call: prepared.setup_call(),
            call_template: prepared.call_template(),
            notes: prepared.notes(),
            state: read_state(&path, &after)?,
            change,
            summary: prepared.summary.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n  <code><![CDATA[to setup\nend\n]]></code>\n  <widgets>\n    <view x=\"210\" wrappingAllowedX=\"false\" y=\"10\" frameRate=\"30.0\" minPycor=\"0\" height=\"280\" showTickCounter=\"true\" patchSize=\"30.0\" fontSize=\"10\" wrappingAllowedY=\"false\" width=\"370\" tickCounterLabel=\"ticks\" maxPycor=\"8\" updateMode=\"1\" maxPxcor=\"11\" minPxcor=\"0\"></view>\n  </widgets>\n  <info></info>\n  <turtleShapes></turtleShapes>\n  <linkShapes></linkShapes>\n</model>\n";

    #[test]
    fn the_library_catalog_and_its_files_agree() {
        assert_eq!(catalog_problems(), Vec::<String>::new());
        let lines = CATALOG_JSONL
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.trim().starts_with('#'))
            .count();
        assert_eq!(library_entries().len(), lines);
        // Every registered library file declares no globals, breeds or agent variables a model
        // would have to have.
        for (name, text) in REPORTER_LIBRARY {
            let s = logos_syntax::structure_of([text]);
            assert!(s.globals.is_empty(), "{name} declares globals");
            assert!(s.breeds.is_empty(), "{name} declares breeds");
            assert!(
                s.turtles_own.is_empty() && s.patches_own.is_empty() && s.links_own.is_empty(),
                "{name} declares agent variables"
            );
        }
    }

    #[test]
    fn the_catalog_is_one_entry_per_line() {
        let e = parse_catalog(
            "# a comment\n\n{\"id\": \"a-b\", \"label\": \"A\", \"description\": \"\", \"kind\": \"page-only\", \"subject\": \"S\", \"subjects\": [\"S\"], \"topic\": \"T\", \"status\": \"draft\", \"evidence\": \"e\", \"source\": null, \"code\": \"x\"}\n",
        )
        .unwrap();
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].kind, EquationKind::PageOnly);
        let err = parse_catalog("{\"id\": \"a\"}\n{\"id\": \"b\",\n")
            .err()
            .unwrap();
        assert!(err.contains("line 1"), "{err}");
    }

    #[test]
    fn a_catalog_with_no_entries_or_an_id_twice_is_refused_at_load() {
        let line = |id: &str| {
            format!(
                "{{\"id\": \"{id}\", \"label\": \"A\", \"description\": \"\", \"kind\": \"page-only\", \"subject\": \"S\", \"subjects\": [\"S\"], \"topic\": \"T\", \"status\": \"draft\", \"evidence\": \"e\", \"source\": null, \"code\": \"x\"}}\n"
            )
        };
        for text in ["", "\n\n", "# only\n# comments\n"] {
            let err = load_catalog(text).err().unwrap();
            assert!(err.contains("no entries"), "{err}");
        }
        let err = load_catalog(&format!("{}{}", line("a-b"), line("A-B")))
            .err()
            .unwrap();
        assert!(err.contains("used twice"), "{err}");
        let err = load_catalog(&line(EQUATIONS[0].id)).err().unwrap();
        assert!(err.contains("used twice"), "{err}");
        assert_eq!(load_catalog(&line("a-b")).unwrap().len(), 1);
        // The built-in catalog: every entry line is an entry, and there are some.
        let lines = CATALOG_JSONL
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.trim().starts_with('#'))
            .count();
        assert!(lines > 0);
        assert_eq!(library_entries().len(), lines);
    }

    #[test]
    fn a_procedures_header_is_found_however_it_is_written() {
        for text in [
            "to-report f[ a ]\n  report a\nend\n",
            "  to-report f [ a ]\n  report a\n  end\n",
            "TO-REPORT F [ a ]\n  report a\nEND\n",
            "to-report f\n  report 1\nend\n",
        ] {
            let src = procedure_source(text, "f");
            assert!(
                src.trim_end().to_ascii_lowercase().ends_with("end"),
                "{text:?} gave {src:?}"
            );
            assert!(
                src.to_ascii_lowercase().contains("report"),
                "{text:?} gave {src:?}"
            );
        }
        assert_eq!(procedure_source("to-report fx [ a ]\nend\n", "f"), "");
        assert_eq!(procedure_source("total f\n", "f"), "");
        assert!(draws_random_numbers(
            "TO-REPORT g[ a ]\n  report one-of a\nEND\n",
            "g"
        ));
    }

    #[test]
    fn files_are_copied_only_with_the_edit_and_removed_when_it_fails() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("m.nlogox");
        std::fs::write(&path, MODEL).unwrap();
        let params = EquationParams {
            equation: "logistic-growth".into(),
            arguments: [
                ("n-now".to_owned(), "1".to_owned()),
                ("growth-r".to_owned(), "0.5".to_owned()),
                ("capacity-k".to_owned(), "10".to_owned()),
            ]
            .into(),
            ..EquationParams::default()
        };
        let lib = dir.path().join("eq-ecology.nls");
        let prepared = prepare(&path, MODEL, &params).unwrap();
        assert!(!lib.exists(), "prepare wrote a file");
        assert!(prepared.changes_code());
        // The host's edit fails: the copy goes again.
        let failed: Result<Option<()>, String> =
            prepared.run(|| Err("the edit failed".to_owned()), |e| e.message);
        assert_eq!(failed.unwrap_err(), "the edit failed");
        assert!(!lib.exists(), "the copy stayed after the edit failed");
        // The edit works: the copy is there, the library's own.
        let mut n = Nlogox::parse(MODEL).unwrap();
        let done: Result<Option<String>, CallError> = prepared.run(|| prepared.edit(&mut n), |e| e);
        assert!(done.unwrap().is_some());
        assert_eq!(
            normalized(&std::fs::read_to_string(&lib).unwrap()),
            normalized(library_text("eq-ecology.nls"))
        );
        // Now included: nothing to change, nothing written, the edit not run.
        std::fs::remove_file(&lib).unwrap();
        std::fs::write(&lib, library_text("eq-ecology.nls")).unwrap();
        let again = prepare(&path, n.text(), &params).unwrap();
        assert!(!again.changes_code());
        let ran: Result<Option<()>, String> = again.run(
            || -> Result<(), String> { panic!("the edit ran with nothing to change") },
            |e| e.message,
        );
        assert!(ran.unwrap().is_none());
    }

    #[test]
    fn making_turtles_counts_as_drawing_random_numbers() {
        let text = "to-report a\n  crt 1\n  report 0\nend\n\nto-report b\n  ask patch 0 0 [ sprout-wolves 1 ]\n  report 0\nend\n\nto-report c\n  create-sheep 2\n  report 0\nend\n\nto-report d\n  create-link-with turtle 0\n  report 0\nend\n";
        assert!(draws_random_numbers(text, "a"));
        assert!(draws_random_numbers(text, "b"));
        assert!(draws_random_numbers(text, "c"));
        assert!(makes_turtles("create-sheep") && makes_turtles("sprout-wolves"));
        assert!(!makes_turtles("create-link-with") && !makes_turtles("create-ordered-turtles"));
        assert!(!makes_turtles("hatch"));
    }

    #[test]
    fn a_reporters_code_is_its_comment_and_procedure() {
        let text = "; file comment\n\n; about f\nto-report f [ a ]\n  report a\nend\n\nto g\nend\n";
        assert_eq!(
            procedure_source(text, "f"),
            "; about f\nto-report f [ a ]\n  report a\nend\n"
        );
        assert_eq!(procedure_source(text, "g"), "to g\nend\n");
        assert_eq!(procedure_source(text, "fx"), "");
    }

    fn arg(name: &str, default: Option<&str>) -> ArgDescriptor {
        ArgDescriptor {
            name: name.into(),
            description: String::new(),
            unit: String::new(),
            default: default.map(Into::into),
            value_type: "number".into(),
        }
    }

    fn entry(kind: EquationKind) -> &'static LibraryEntry {
        Box::leak(Box::new(LibraryEntry {
            id: "x".into(),
            label: "X".into(),
            description: String::new(),
            reference: String::new(),
            kind,
            subject: "S".into(),
            subjects: vec!["S".into()],
            topic: "T".into(),
            status: CheckStatus::Draft,
            evidence: "e".into(),
            source: None,
            library_file: None,
            requires_files: Vec::new(),
            reporter: Some("f".into()),
            arguments: vec![arg("a", None), arg("b", Some("2"))],
            returns: None,
            uses_random: false,
            same_numbers: None,
            code: Some("diffuse chemical 0.5".into()),
        }))
    }

    #[test]
    fn a_page_only_equation_cannot_be_applied() {
        let model = Nlogox::parse(MODEL).unwrap();
        let params = EquationParams {
            equation: "x".into(),
            ..EquationParams::default()
        };
        let Err(err) = plan_library(
            Path::new("."),
            &model,
            &params,
            entry(EquationKind::PageOnly),
        ) else {
            panic!("a page-only equation was planned");
        };
        assert!(
            err.message.contains("shown as code only"),
            "{}",
            err.message
        );
        let d = library_descriptor(entry(EquationKind::PageOnly));
        assert_eq!(d.code.as_deref(), Some("diffuse chemical 0.5"));
        assert!(d.call_template.is_none() && d.files.is_empty());
    }

    #[test]
    fn the_call_template_fills_in_what_is_given() {
        let e = entry(EquationKind::Reporter);
        assert_eq!(call_template(e, &BTreeMap::new(), false), "f a b");
        assert_eq!(call_template(e, &BTreeMap::new(), true), "f a 2");
        let given: BTreeMap<String, String> = [("a".to_owned(), "count turtles".to_owned())].into();
        assert_eq!(call_template(e, &given, true), "f (count turtles) 2");
        let given: BTreeMap<String, String> = [("b".to_owned(), "[1 2]".to_owned())].into();
        assert_eq!(call_template(e, &given, true), "f a [1 2]");
        let given: BTreeMap<String, String> = [
            ("A".to_owned(), "[x] of turtle 0".to_owned()),
            ("b".to_owned(), "(a) + (b)".to_owned()),
        ]
        .into();
        assert_eq!(
            call_template(e, &given, true),
            "f ([x] of turtle 0) ((a) + (b))"
        );
        assert_eq!(call_argument("(count turtles)"), "(count turtles)");
        assert_eq!(call_argument("-5"), "-5");
        assert_eq!(call_argument("\"a b\""), "(\"a b\")");
        assert_eq!(call_argument("[1 2] ] [3]"), "([1 2] ] [3])");
    }

    #[test]
    fn random_draws_are_found_in_the_reporter_and_what_it_calls() {
        let text = "to-report pick [ xs ]\n  report helper xs ; one-of in a comment does not count\nend\n\nto-report helper [ xs ]\n  report one-of xs\nend\n\nto-report plain [ x ]\n  report x * 2 ; random\nend\n\nto-report named [ x ]\n  report word \"random\" x\nend\n";
        assert!(draws_random_numbers(text, "pick"));
        assert!(draws_random_numbers(text, "helper"));
        assert!(!draws_random_numbers(text, "plain"));
        assert!(!draws_random_numbers(text, "named"));
    }
}
