//! QuantWealth library (`quantwealth.nls`): a grave-wealth index for archaeology, written as plain
//! NetLogo 7.0.4 reporters over lists. A grave table is a list of rows (what `csv:from-file`
//! gives) and a type dictionary a second table, so the index runs on any uploaded grave table.
//!
//! Level A is the data-driven prestige method of Nørtoft (2025) with the changes of Nørtoft and
//! Rohrlach (2026): TOT+1, a prestige weight per object type, `prestige_total`, `count_bonus`,
//! `combined_total`, and the unbiased and absolute Gini of adult and non-adult graves. Level B is
//! the six-measure sum of the 2026 Bohemian recipe as read, with the choices the paper leaves
//! open fixed by the shared index definition (numbered C1 to C24 in the doc page). The method is
//! fixed and the file has no settings, so applying it writes one file and adds one include, like
//! the noise-color library. Its names all start `qw-`; the one declaration it makes is
//! `extensions [ csv ]`, for the reporter that reads a CSV file.

use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::behavior::AddedFile;
use crate::edit::Change;
use crate::library::{self, Applied, Library, Presence};
use crate::{CallError, Entry};

pub const NLS_FILE: &str = "quantwealth.nls";
const NLS: &str = include_str!("quantwealth.nls");

/// The published sources of the method, in the form the Info tab cites them. Each entry says what
/// it is the source of.
pub const REFERENCES: &[&str] = &[
    "Nørtoft, M. (2025). QuantWealth.eu: an online app for easy quantitative wealth and inequality studies. SocArXiv preprint, doi:10.31235/osf.io/wzcqy_v1. (Level A: TOT+1, prestige weights, count bonus, the Gini and the absolute Gini.)",
    "Nørtoft, M. (2022). A new framework for quantifying prehistoric grave wealth. Journal of Computer Applications in Archaeology, 5(1), 123-139. doi:10.5334/jcaa.86. (The multi-proxy framework the six measures come from.)",
    "Nørtoft, M., & Rohrlach, A. B. (2026). Cooperation and Competition: Changes in Wealth, Power, and Patrilines in the Czech Corded Ware Culture. Journal of Neolithic Archaeology, 28, 215-263. doi:10.12766/jna.2026.7. (The 2026 changes to the prestige weights and the six-measure sum.)",
    "Nørtoft, M., & Rohrlach, A. B. (2026). Supplementary data and R scripts for the Czech Corded Ware wealth study. Zenodo, doi:10.5281/zenodo.23882268. (What the authors' scripts do where the paper is silent; see the doc page.)",
    "Bandyopadhyay, S. (2018). The absolute Gini is a more reliable measure of inequality for time dependent analyses (compared with the relative Gini). Economics Letters, 162, 135-139. doi:10.1016/j.econlet.2017.07.012. (The absolute Gini, the Gini times the mean.)",
    "Oka, R., Ames, N., Chesson, M. S., Kuijt, I., Kusimba, C. M., Gogte, V. D., & Dandekar, A. (2018). Dreaming beyond Gini: methodological steps toward a composite archaeological inequality index. In T. A. Kohler & M. E. Smith (Eds.), Ten Thousand Years of Inequality: The Archaeology of Wealth Differences (pp. 67-95). University of Arizona Press. (The small-sample Gini and the composite index the 2026 paper cites; the composite index is not built here.)",
];

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct QuantwealthReporter {
    pub name: String,
    pub arguments: Vec<String>,
    pub returns: String,
    pub description: String,
    /// Whether it draws from the caller's random-number generator.
    pub draws_random_numbers: bool,
}

fn reporter(
    name: &str,
    arguments: &[&str],
    returns: &str,
    description: &str,
) -> QuantwealthReporter {
    QuantwealthReporter {
        name: name.into(),
        arguments: arguments.iter().map(|s| (*s).into()).collect(),
        returns: returns.into(),
        description: description.into(),
        draws_random_numbers: false,
    }
}

/// One column role the reporters read from a table, and the default column it is mapped to.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct QuantwealthRole {
    pub role: String,
    pub default_column: String,
    pub table: String,
    pub required: bool,
    pub meaning: String,
}

fn role(role: &str, column: &str, table: &str, required: bool, meaning: &str) -> QuantwealthRole {
    QuantwealthRole {
        role: role.into(),
        default_column: column.into(),
        table: table.into(),
        required,
        meaning: meaning.into(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct QuantwealthCatalog {
    pub id: String,
    pub label: String,
    pub description: String,
    pub file: String,
    pub references: Vec<String>,
    /// The columns a table is read from, by role; a mapping renames them.
    pub roles: Vec<QuantwealthRole>,
    pub reporters: Vec<QuantwealthReporter>,
    pub method: Vec<String>,
    /// Where the 2026 authors' scripts, or the paper, differ from what this library computes.
    pub choices: Vec<String>,
    pub limits: Vec<String>,
}

pub fn catalog() -> QuantwealthCatalog {
    let roles = vec![
        role("id", "grave_id", "grave table", true, "Unique grave id."),
        role(
            "phase",
            "phase",
            "grave table",
            false,
            "Phase name; qw-where-phase picks one phase's graves for phase-specific weights.",
        ),
        role(
            "n-adults",
            "n_adults",
            "grave table",
            false,
            "Adults in the grave. With no n-adults and no n-nonadults column every grave is one adult.",
        ),
        role(
            "n-nonadults",
            "n_nonadults",
            "grave table",
            false,
            "Non-adults in the grave; adults plus non-adults must be at least 1.",
        ),
        role(
            "depth",
            "grave_depth_cm",
            "grave table",
            false,
            "Grave-pit depth (Level B); blank is missing and takes the median of the others.",
        ),
        role(
            "meat",
            "meat_kg",
            "grave table",
            false,
            "Usable meat in kilograms (Level B); blank is 0.",
        ),
        role(
            "obj_<type>",
            "obj_<type>",
            "grave table",
            true,
            "One column per object type: a count, blank = 0. Named by the type dictionary plus a prefix (qw-type-headers) or by every column with the prefix (qw-prefixed-headers).",
        ),
        role(
            "type",
            "type",
            "type dictionary",
            true,
            "The object type, in the order of the object columns.",
        ),
        role(
            "skill",
            "skill_hours",
            "type dictionary",
            false,
            "Skill-weighted manufacturing hours per item (Level B); blank is 0.",
        ),
        role(
            "travel",
            "travel_hours",
            "type dictionary",
            false,
            "Weighted travel hours from the raw-material source per item (Level B); blank is 0.",
        ),
    ];
    let reporters = vec![
        reporter(
            "qw-read-table",
            &["path"],
            "list of rows",
            "A CSV file as a list of rows, the header first (csv:from-file; the model runs it, so a relative path is relative to the model's folder).",
        ),
        reporter(
            "qw-default-mapping",
            &[],
            "list",
            "The default [role column-name] pairs of the grave table.",
        ),
        reporter(
            "qw-default-type-mapping",
            &[],
            "list",
            "The default [role column-name] pairs of the type dictionary.",
        ),
        reporter(
            "qw-default-prefix",
            &[],
            "string",
            "The prefix of the object columns, obj_.",
        ),
        reporter(
            "qw-prefixed-headers",
            &["table", "prefix"],
            "list",
            "The header names of the table that start with the prefix, in column order.",
        ),
        reporter(
            "qw-types",
            &["dict-table", "dict-mapping"],
            "list",
            "The type dictionary as a list of [type skill-hours travel-hours].",
        ),
        reporter(
            "qw-type-headers",
            &["types", "prefix"],
            "list",
            "The object column names: the prefix plus each type's name.",
        ),
        reporter(
            "qw-graves",
            &["table", "mapping", "type-headers"],
            "list",
            "The graves of a table, each [id phase n-adults n-nonadults depth meat counts]. Blank counts are 0; a negative or fractional count, or a grave with no individual, is an error.",
        ),
        reporter(
            "qw-where-phase",
            &["graves", "phase"],
            "list",
            "The graves of one phase; pass them to the other reporters for phase-specific weights.",
        ),
        reporter(
            "qw-tot1s",
            &["graves"],
            "list",
            "TOT+1 of each grave: 1 plus the number of types present, before the division for several burials.",
        ),
        reporter(
            "qw-type-weights",
            &["graves"],
            "list",
            "The prestige weight of each type: the mean TOT+1 of the graves with an adult that have it (the non-adult graves if only they have it, 0 if none).",
        ),
        reporter(
            "qw-childonly-flags",
            &["graves"],
            "list of booleans",
            "True for a type that only non-adult graves have.",
        ),
        reporter(
            "qw-level-a",
            &["graves"],
            "list of [tot1 prestige-total count-bonus combined-total]",
            "Level A for each grave, with the weights of these graves; each value divided by the number of adults (of non-adults if none).",
        ),
        reporter(
            "qw-level-a-with",
            &["graves", "weights"],
            "list",
            "The same with given weights, for example weights estimated on adults of another table.",
        ),
        reporter(
            "qw-gini",
            &["xs"],
            "list [n gini mean absolute]",
            "The unbiased Gini ((2S/T - (n+1)) / (n-1) on the sorted values), the mean and the absolute Gini; gini and absolute are false when n < 2 or the total is not above 0.",
        ),
        reporter(
            "qw-group-ginis",
            &["graves", "values"],
            "list of two qw-gini results",
            "The Gini of one value per grave for graves with an adult, then for the other graves.",
        ),
        reporter(
            "qw-measures-b",
            &["graves", "types"],
            "list",
            "Level B's six measures of each grave [prestige skill scarcity travel meat depth], before the transform.",
        ),
        reporter(
            "qw-ihs",
            &["x"],
            "number",
            "The inverse hyperbolic sine, ln (x + sqrt (x x + 1)), by NetLogo's ln.",
        ),
        reporter(
            "qw-min-max",
            &["xs"],
            "list",
            "Each value as (v - lo) / (hi - lo); 0 for every value if all are equal.",
        ),
        reporter(
            "qw-level-b",
            &["graves", "types"],
            "list of [wealth6 material5]",
            "The six normalized measures summed (0 to 6), and the first five summed (the non-adult measure).",
        ),
        reporter(
            "qw-result-rows-a",
            &["graves"],
            "list of rows",
            "A header row and Level A's four values per grave, ready for csv:to-file.",
        ),
        reporter(
            "qw-result-rows-b",
            &["graves", "types"],
            "list of rows",
            "A header row and Level B's two values per grave, ready for csv:to-file.",
        ),
    ];
    QuantwealthCatalog {
        id: "quantwealth".into(),
        label: "QuantWealth: a grave-wealth index".into(),
        description: "Scores graves by how much display their goods show and measures how unequal a group of graves is. It works on any grave table (one row per grave, a count per object type) plus a type dictionary. Level A is the data-driven method: the more rich graves a type turns up in, the more prestige it carries. Level B sums six normalized measures.".into(),
        file: NLS_FILE.into(),
        references: REFERENCES.iter().map(|s| (*s).into()).collect(),
        roles,
        reporters,
        method: vec![
            "TOT+1 of a grave = 1 plus the number of object types present (the pit counts as one act).".into(),
            "Weight of a type = the mean TOT+1 of the graves with an adult that have it; if only non-adult graves have it, their mean; if no grave has it, 0.".into(),
            "prestige_total = 1 plus the weights of the types present; count_bonus = the sum over present types of (sqrt count - 1); combined_total = their sum.".into(),
            "Each value is divided by the number of adults, or of non-adults if there are no adults.".into(),
            "Gini of a group: sorted values, S = sum of i x(i), T = sum of x(i), G = ((2S)/T - (n+1)) / (n-1); absolute Gini = G times T/n. Graves with an adult and the other graves are separate groups.".into(),
            "Level B: prestige, skill, scarcity, travel, meat, depth per grave; ihs on the first five; min-max over the table; wealth6 = the six summed, material5 = the first five.".into(),
            "Every sum is one running total in table order (graves) and column order (types).".into(),
        ],
        choices: vec![
            "Weights use TOT+1 (the paper's p. 228 wording); the authors' R scripts use plain TOT for the weights and no +1 in prestige_total, and round prestige_total to 2 decimals. This library follows the shared definition (C8, C13), not the scripts.".into(),
            "The 2026 prestige has no count bonus in the scripts; combined_total is the 2025 preprint's measure and Level B uses prestige_total alone.".into(),
            "Scarcity in Level B is N / n_t (the 2022 form, rarer = higher); the scripts use a graves' share of a material's total per region and phase instead.".into(),
            "Level B normalizes over the graves given; the scripts rescale over all adult graves of all regions and phases and divide by the number of adults after normalizing, where this library divides before (C15, C23).".into(),
            "Weights are over the table given; the scripts use phase-specific weights. Pass one phase at a time (qw-where-phase) to match them.".into(),
        ],
        limits: vec![
            "Bootstrap intervals, the composite inequality index (CAI) and wealth deciles are not computed.".into(),
            "A table needs at least one grave; the Gini is undefined (false) for fewer than two graves or a total of 0.".into(),
            "Counts must be whole numbers; blank means 0, so a cell holding a literal 0 is absent, not present.".into(),
            "NetLogo cannot read a .dictionary.toml: columns are named by a mapping list and a type dictionary table.".into(),
        ],
    }
}

/// The text of `quantwealth.nls`.
pub fn generate_nls() -> String {
    NLS.to_owned()
}

/// Adds `__includes [ "quantwealth.nls" ]` to the model's code.
pub fn include_in_code(code: &str) -> String {
    library::include_in_code::<Quantwealth>(code)
}

/// Writes `quantwealth.nls` into `dir`, renaming the file's locals that clash with names in the
/// model that includes it, and registering it in `logos.toml` if the folder is a project.
pub fn write_files(dir: &Path) -> Result<Vec<AddedFile>, CallError> {
    library::write_files::<Quantwealth>(dir)
}

pub(crate) fn entries() -> Vec<Entry> {
    library::entries::<Quantwealth>()
}

/// The QuantWealth library, for the shared capabilities in [`crate::library`].
pub struct Quantwealth;

impl Library for Quantwealth {
    const FILE: &'static str = NLS_FILE;
    const FILE_DESCRIPTION: &'static str = "NetLogo 7.0.4 QuantWealth grave-wealth reporters";
    const LIST_NAME: &'static str = "quantwealth.list";
    const LIST_DESCRIPTION: &'static str = "Describe the QuantWealth library: a grave-wealth index (Nørtoft 2022, 2025; Nørtoft and Rohrlach 2026) as plain NetLogo reporters over a grave table and a type dictionary, with its references, columns, reporters, method, the choices that differ from the authors' scripts, and limits.";
    const READ_NAME: &'static str = "quantwealth.read";
    const READ_DESCRIPTION: &'static str =
        "Read whether the model has quantwealth.nls beside it and includes it.";
    const APPLY_NAME: &'static str = "quantwealth.apply";
    const APPLY_DESCRIPTION: &'static str = "Add the QuantWealth library to a model: write quantwealth.nls beside it and add it to the model's __includes. It adds no variables or widgets (it declares the csv extension); the model calls qw-read-table, qw-graves, qw-level-a, qw-level-b and the other qw- reporters.";
    const APPLY_SUMMARY: &'static str = "Add the QuantWealth grave-wealth library";
    type Catalog = QuantwealthCatalog;
    type State = QuantwealthState;
    type ApplyOutput = QuantwealthApplyOutput;

    fn catalog() -> QuantwealthCatalog {
        self::catalog()
    }

    fn nls() -> String {
        generate_nls()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct QuantwealthState {
    /// Whether `quantwealth.nls` is beside the model.
    pub present: bool,
    /// Whether the model's code includes it.
    pub included: bool,
}

impl From<Presence> for QuantwealthState {
    fn from(p: Presence) -> Self {
        Self {
            present: p.present,
            included: p.included,
        }
    }
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct QuantwealthApplyOutput {
    pub files: Vec<AddedFile>,
    pub change: Change,
    pub summary: String,
}

impl From<Applied> for QuantwealthApplyOutput {
    fn from(a: Applied) -> Self {
        Self {
            files: a.files,
            change: a.change,
            summary: a.summary,
        }
    }
}
