//! Fire-spread library (`fire-spread.nls`): the Canadian FBP system's surface rate of spread and
//! minimum travel time across terrain, as plain NetLogo 7.0.4 code. See
//! `docs/fire-spread-library.md` for the method, its sources and its checks.
//!
//! Like the noise-color library it has no settings file: the method is fixed, and the model
//! supplies its terrain, fuel and weather through the patch variables and commands the file
//! declares. The code is `fire_spread.nls` plus the three tables of moves (8, 16 and 32), which
//! are generated here from the specification's rules (exact integer arithmetic for the pieces a
//! move crosses) so that the numbers have one source.

use std::cmp::Ordering;
use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::behavior::AddedFile;
use crate::edit::Change;
use crate::library::{self, Applied, Library, Presence};
use crate::{CallError, Entry};

pub const NLS_FILE: &str = "fire-spread.nls";
const NLS: &str = include_str!("fire_spread.nls");

/// The published sources, in the form the Info tab cites them.
pub const REFERENCES: &[&str] = &[
    "Forestry Canada Fire Danger Group (1992). Development and structure of the Canadian Forest Fire Behavior Prediction System. Information Report ST-X-3. Forestry Canada, Ottawa.",
    "Wotton, B. M., Alexander, M. E., & Taylor, S. W. (2009). Updates and revisions to the 1992 Canadian Forest Fire Behavior Prediction System. Information Report GLC-X-10. Natural Resources Canada, Canadian Forest Service, Great Lakes Forestry Centre.",
    "Van Wagner, C. E. (1987). Development and structure of the Canadian Forest Fire Weather Index System. Forestry Technical Report 35. Canadian Forestry Service, Ottawa.",
    "Finney, M. A. (2002). Fire growth using minimum travel time methods. Canadian Journal of Forest Research, 32(8), 1420-1424.",
    "Anderson, D. H., Catchpole, E. A., de Mestre, N. J., & Parkes, T. (1982). Modelling the spread of grass fires. Journal of the Australian Mathematical Society, Series B, 23, 451-466. (The elliptical fire shape.)",
    "Richards, G. D. (1990). An elliptical growth model of forest fire fronts and its numerical solution. International Journal for Numerical Methods in Engineering, 30(6), 1163-1179.",
    "Horn, B. K. P. (1981). Hill shading and the reflectance map. Proceedings of the IEEE, 69(1), 14-47. (The slope's weighted differences.)",
];

/// The fuel types the library knows, as ST-X-3 names them.
pub const FUELS: &[(&str, &str)] = &[
    ("C-1", "Spruce-lichen woodland"),
    ("C-2", "Boreal spruce"),
    ("C-3", "Mature jack or lodgepole pine"),
    ("C-4", "Immature jack or lodgepole pine"),
    ("C-5", "Red and white pine"),
    ("C-7", "Ponderosa pine-Douglas-fir"),
    ("D-1", "Leafless aspen"),
    (
        "M-1",
        "Boreal mixedwood, leafless (percent conifer set per patch)",
    ),
    (
        "M-2",
        "Boreal mixedwood, green (percent conifer set per patch)",
    ),
    ("S-1", "Jack or lodgepole pine slash"),
    ("S-2", "White spruce-balsam slash"),
    ("S-3", "Coastal cedar-hemlock-Douglas-fir slash"),
    ("O-1a", "Matted grass"),
    ("O-1b", "Standing grass"),
    (
        "non-fuel",
        "Cannot burn: fire neither enters nor crosses it",
    ),
    ("water", "Cannot burn: fire neither enters nor crosses it"),
];

// ---------------------------------------------------------------- the moves

/// A positive-denominator fraction, enough for the move tables' exact arithmetic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Frac(i64, i64);

impl Frac {
    fn new(n: i64, d: i64) -> Self {
        let g = gcd(n.abs(), d.abs()).max(1);
        let s = if d < 0 { -1 } else { 1 };
        Frac(s * n / g, s * d / g)
    }
}

impl PartialOrd for Frac {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl Ord for Frac {
    fn cmp(&self, o: &Self) -> Ordering {
        (self.0 * o.1).cmp(&(o.0 * self.1))
    }
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// The pieces of a move: `((dcol, drow_south), weight)`, with integer weights over a common
/// denominator. A piece of zero length (a corner) drops out.
type Pieces = Vec<((i64, i64), i64)>;

fn crossing(dx: i64, dy: i64) -> (Pieces, i64) {
    let mut ts = vec![Frac(0, 1), Frac(1, 1)];
    for n in [dx, dy] {
        if n != 0 {
            for k in 0..n.abs() {
                ts.push(Frac::new(2 * k + 1, 2 * n.abs()));
            }
        }
    }
    ts.sort();
    ts.dedup();
    let mut parts: Vec<((i64, i64), Frac)> = Vec::new();
    for w in ts.windows(2) {
        let (t0, t1) = (w[0], w[1]);
        let len = Frac::new(t1.0 * t0.1 - t0.0 * t1.1, t0.1 * t1.1);
        // The midpoint of the piece, and the patch it lies in: floor(coordinate + 1/2).
        let tm = Frac::new(t0.0 * t1.1 + t1.0 * t0.1, 2 * t0.1 * t1.1);
        let cell = |d: i64| {
            let x = Frac::new(d * tm.0, tm.1);
            (2 * x.0 + x.1).div_euclid(2 * x.1)
        };
        parts.push(((cell(dx), cell(dy)), len));
    }
    let mut den = 1;
    for (_, f) in &parts {
        den = den / gcd(den, f.1) * f.1;
    }
    (
        parts
            .into_iter()
            .map(|(c, f)| (c, f.0 * (den / f.1)))
            .collect(),
        den,
    )
}

/// The neighborhood of 8, 16 or 32 moves (dx east, dy south), clockwise by heading from north,
/// ordered by exact comparison of quadrant and cross product, never by an angle.
fn moves(n: i64) -> Vec<(i64, i64)> {
    let mut out = Vec::new();
    for dx in -3..=3_i64 {
        for dy in -3..=3_i64 {
            if (dx, dy) == (0, 0) || gcd(dx.abs(), dy.abs()) != 1 {
                continue;
            }
            let span = dx.abs().max(dy.abs());
            if (n == 8 && span > 1) || (n == 16 && span > 2) || (n == 32 && span > 3) {
                continue;
            }
            if n == 16 && span == 2 && dx.abs().min(dy.abs()) != 1 {
                continue;
            }
            out.push((dx, dy));
        }
    }
    let key = |&(dx, dy): &(i64, i64)| {
        let (e, nth) = (dx, -dy);
        let quadrant = if e >= 0 && nth > 0 {
            0
        } else if e > 0 && nth <= 0 {
            1
        } else if e <= 0 && nth < 0 {
            2
        } else {
            3
        };
        let f = if (quadrant == 0 || quadrant == 2) && nth != 0 {
            Frac::new(e, nth)
        } else if e != 0 {
            Frac::new(-nth, e)
        } else {
            Frac(0, 1)
        };
        (quadrant, f)
    };
    out.sort_by_key(key);
    out
}

fn moves_nls() -> String {
    let mut out = String::from(
        "\n;; ---------------------------------------------------------------- move tables (generated)\n;; A move: [dx dy-north length ux uy den parts]; parts: [[dcol drow-south weight] ...] from the start.\n",
    );
    for n in [8, 16, 32] {
        let items: Vec<String> = moves(n)
            .into_iter()
            .map(|(dx, dy)| {
                let (parts, den) = crossing(dx, dy);
                let norm = ((dx * dx + dy * dy) as f64).sqrt();
                let ux = dx as f64 / norm;
                let uy = (-dy) as f64 / norm;
                let ps: Vec<String> = parts
                    .iter()
                    .map(|((pc, pr), w)| format!("[{pc} {pr} {w}]"))
                    .collect();
                format!(
                    "(list {dx} {} (fire-spread-cell-size * {norm:?}) {ux:?} {uy:?} {:?} [{}])",
                    -dy,
                    den as f64,
                    ps.join(" ")
                )
            })
            .collect();
        out.push_str(&format!(
            "\nto-report fire-spread-moves-{n}\n  report (list\n    {}\n  )\nend\n",
            items.join("\n    ")
        ));
    }
    out
}

/// The text of `fire-spread.nls`.
pub fn generate_nls() -> String {
    NLS.replace(";; @moves\n", &moves_nls())
}

// ---------------------------------------------------------------- catalog

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FireSpreadEntry {
    pub name: String,
    /// `command`, `reporter`, `patch variable` or `patch reporter`.
    pub kind: String,
    pub arguments: Vec<String>,
    pub description: String,
}

fn item(name: &str, kind: &str, arguments: &[&str], description: &str) -> FireSpreadEntry {
    FireSpreadEntry {
        name: name.into(),
        kind: kind.into(),
        arguments: arguments.iter().map(|s| (*s).into()).collect(),
        description: description.into(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FireSpreadFuel {
    pub code: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FireSpreadCatalog {
    pub id: String,
    pub label: String,
    pub description: String,
    pub file: String,
    pub references: Vec<String>,
    pub fuels: Vec<FireSpreadFuel>,
    /// What the model sets, what it calls, and what it reads back.
    pub inputs: Vec<FireSpreadEntry>,
    pub commands: Vec<FireSpreadEntry>,
    pub outputs: Vec<FireSpreadEntry>,
    pub limits: Vec<String>,
}

pub fn catalog() -> FireSpreadCatalog {
    FireSpreadCatalog {
        id: "fire-spread".into(),
        label: "Fire spread across terrain: FBP surface rates and minimum travel time".into(),
        description: "The head, back and flank rates of the Canadian Forest Fire Behavior Prediction System with slope and wind, an elliptical fire shape, and the arrival time at every patch by minimum travel time on the grid (8, 16 or 32 moves). Deterministic: it draws no random numbers.".into(),
        file: NLS_FILE.into(),
        references: REFERENCES.iter().map(|s| (*s).into()).collect(),
        fuels: FUELS
            .iter()
            .map(|(c, l)| FireSpreadFuel { code: (*c).into(), label: (*l).into() })
            .collect(),
        inputs: vec![
            item("fire-spread-elevation", "patch variable", &[], "Ground height in m."),
            item("fire-spread-fuel", "patch variable", &[], "An FBP fuel type as text (see fuels)."),
            item("fire-spread-conifer", "patch variable", &[], "Percent conifer for M-1 and M-2."),
            item("fire-spread-set-weather", "command", &["rows"], "Rows of [start ffmc bui u v]: the weather from start (minutes) on; wind components in km/h toward east and north."),
            item("fire-spread-set-curing", "command", &["percent"], "Degree of curing of grass fuel, before fire-spread-setup."),
        ],
        commands: vec![
            item("fire-spread-setup", "command", &["n-moves", "cell-size"], "Reads the fuel types, works out the slope (Horn 1981), clears the arrival times. n-moves 8, 16 or 32; cell-size in m."),
            item("fire-spread-ignite", "command", &["patch", "start"], "Starts a fire on a patch that can burn at a time in minutes."),
            item("fire-spread-run-until", "command", &["horizon"], "Settles the patches reached before the horizon; calling again continues where it stopped."),
            item("fire-spread-solve", "command", &[], "Settles every patch the fire can reach."),
        ],
        outputs: vec![
            item("fire-spread-arrival", "patch variable", &[], "Minutes from the run's start; -1 if not reached."),
            item("fire-spread-settled?", "patch variable", &[], "Whether the arrival is final."),
            item("fire-spread-source", "patch variable", &[], "The number of the ignition that reached it first."),
            item("fire-spread-rates-in", "command", &["s"], "Patch command: fills the patch's rates for weather row s."),
            item("fire-spread-head-rate", "patch reporter", &[], "Head rate in m/min (after fire-spread-rates-in)."),
            item("fire-spread-back-rate", "patch reporter", &[], "Back rate in m/min."),
            item("fire-spread-length-to-breadth", "patch reporter", &[], "The ellipse's length to breadth ratio."),
            item("fire-spread-wind-speed", "patch reporter", &[], "Net effective wind speed in km/h (wind plus the slope's equivalent wind)."),
            item("fire-spread-rate-toward", "patch reporter", &["ux", "uy"], "The rate in m/min toward a unit direction (ux east, uy north)."),
        ],
        limits: vec![
            "Surface fire only: no crown fire, spotting, acceleration from a point ignition, fuel moisture by aspect or suppression.".into(),
            "Fuel types C-6, M-3, M-4 and the grass-slash types beyond those listed are not included; an unknown fuel code is an error, not a silent non-fuel.".into(),
            "Not an operational fire model: for teaching and research, not for forecasts or decisions about real fires.".into(),
            "The world must not wrap, and a patch is one square cell of the given size.".into(),
        ],
    }
}

// ---------------------------------------------------------------- files and capabilities

pub fn include_in_code(code: &str) -> String {
    library::include_in_code::<FireSpread>(code)
}

/// Writes `fire-spread.nls` into `dir`, renaming the file's locals that clash with names in the
/// model that includes it, and registering it in `logos.toml` if the folder is a project.
pub fn write_files(dir: &Path) -> Result<Vec<AddedFile>, CallError> {
    library::write_files::<FireSpread>(dir)
}

pub(crate) fn entries() -> Vec<Entry> {
    library::entries::<FireSpread>()
}

/// The fire-spread library, for the shared capabilities in [`crate::library`].
pub struct FireSpread;

impl Library for FireSpread {
    const FILE: &'static str = NLS_FILE;
    const FILE_DESCRIPTION: &'static str = "NetLogo 7.0.4 fire-spread reporters and commands";
    const LIST_NAME: &'static str = "fire_spread.list";
    const LIST_DESCRIPTION: &'static str = "Describe the fire-spread library: the FBP system's surface rates of spread with slope and wind and minimum-travel-time arrival times, with its references, fuel types, inputs, commands, outputs and limits.";
    const READ_NAME: &'static str = "fire_spread.read";
    const READ_DESCRIPTION: &'static str =
        "Read whether the model has fire-spread.nls beside it and includes it.";
    const APPLY_NAME: &'static str = "fire_spread.apply";
    const APPLY_DESCRIPTION: &'static str = "Add the fire-spread library to a model: write fire-spread.nls beside it and add it to the model's __includes. The file declares its own globals and patch variables (all named fire-spread-...); the model sets the terrain, fuel and weather and calls fire-spread-setup, fire-spread-ignite and fire-spread-solve.";
    const APPLY_SUMMARY: &'static str = "Add the fire-spread library";
    type Catalog = FireSpreadCatalog;
    type State = FireSpreadState;
    type ApplyOutput = FireSpreadApplyOutput;

    fn catalog() -> FireSpreadCatalog {
        self::catalog()
    }

    fn nls() -> String {
        generate_nls()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FireSpreadState {
    pub present: bool,
    pub included: bool,
}

impl From<Presence> for FireSpreadState {
    fn from(p: Presence) -> Self {
        Self {
            present: p.present,
            included: p.included,
        }
    }
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FireSpreadApplyOutput {
    pub files: Vec<AddedFile>,
    pub change: Change,
    pub summary: String,
}

impl From<Applied> for FireSpreadApplyOutput {
    fn from(a: Applied) -> Self {
        Self {
            files: a.files,
            change: a.change,
            summary: a.summary,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_neighborhoods_have_8_16_and_32_moves_in_the_published_order() {
        assert_eq!(moves(8).len(), 8);
        assert_eq!(moves(16).len(), 16);
        assert_eq!(moves(32).len(), 32);
        // (dx east, dy south), clockwise from north.
        assert_eq!(
            moves(8),
            vec![
                (0, -1),
                (1, -1),
                (1, 0),
                (1, 1),
                (0, 1),
                (-1, 1),
                (-1, 0),
                (-1, -1)
            ]
        );
        // The spec's list for 16, as (east, north): (0,1) (1,2) (1,1) (2,1) (1,0) (2,-1) ...
        let sixteen: Vec<(i64, i64)> = moves(16).into_iter().map(|(x, y)| (x, -y)).collect();
        assert_eq!(
            &sixteen[..8],
            &[
                (0, 1),
                (1, 2),
                (1, 1),
                (2, 1),
                (1, 0),
                (2, -1),
                (1, -1),
                (1, -2)
            ]
        );
    }

    #[test]
    fn a_move_crosses_the_patches_the_spec_lists() {
        assert_eq!(crossing(1, 0), (vec![((0, 0), 1), ((1, 0), 1)], 2));
        assert_eq!(crossing(1, 1), (vec![((0, 0), 1), ((1, 1), 1)], 2));
        let (p, den) = crossing(2, 1);
        assert_eq!((p.len(), den), (4, 4));
        assert!(p.iter().all(|(_, w)| *w == 1));
        let (p, den) = crossing(3, 1);
        assert_eq!(den, 6);
        assert_eq!(
            p.iter().map(|(_, w)| *w).collect::<Vec<_>>(),
            vec![1, 2, 2, 1]
        );
        let (p, den) = crossing(3, 2);
        assert_eq!(den, 12);
        assert_eq!(
            p.iter().map(|(_, w)| *w).collect::<Vec<_>>(),
            vec![2, 1, 3, 3, 1, 2]
        );
    }
}
