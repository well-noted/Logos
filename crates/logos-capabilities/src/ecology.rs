//! Ecological process library (`ecology.toml` & `ecology.nls`).
//!
//! Published process models that run on patches, written as plain NetLogo 7.0.4 code, as the
//! behavioral paradigm library (`behavior.rs`) does for agents' decision rules. Each process in
//! the settings is one kind (wind erosion, soil quality) with one or more of that kind's models;
//! the host model maps the models' named inputs to its own variables and the result back to one
//! of them. The design is in `docs/ecology-process-library.md`.
//!
//! The names it adds say what they are, as the behavior library's do: a process's
//! carry the process's name (`wind-erosion-step`, `wind-erosion-soil-loss`), a model's
//! parameters the model's (`shao-lu-an`). The generator writes the legacy names, which
//! start `logos-`, and [`EcologySettings::name_map`] renames them; a model whose code still has
//! them ("before the rename" in the comments below) keeps them (`logos-ecology.nls`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use logos_nlogox::Nlogox;
use logos_project::{FileEntry, Project, Role};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::behavior::{AddedFile, SliderSpec, sanitize_ident};
use crate::edit::Change;
use crate::names::{self, NameMap};
use crate::{CallError, Capability, Category, Context, Entry, ErrorKind, Preview, entry};

pub const SETTINGS_FILE: &str = "ecology.toml";
pub const NLS_FILE: &str = "ecology.nls";
/// The files under their legacy names, which models that use those names include.
pub const LEGACY_SETTINGS_FILE: &str = "logos-ecology.toml";
pub const LEGACY_NLS_FILE: &str = "logos-ecology.nls";

/// The swept variable that numbers an ecology tournament's replicates and seeds its runs. It is
/// not the paradigm tournament's `replicate`, so that a model can include both libraries.
pub const REPLICATE_VARIABLE: &str = "ecology-replicate";
/// [`REPLICATE_VARIABLE`] as the generator writes it.
const LEGACY_REPLICATE: &str = "logos-ecology-replicate";

/// The new name of a name the generator writes: the files' and the replicate's from this
/// table; a process's step (`logos-<process>`), `<process>-step`; anything else, the name
/// without `logos-`.
pub fn new_name(old: &str, processes: &[String]) -> String {
    let lower = old.to_ascii_lowercase();
    match lower.as_str() {
        "logos-ecology.nls" => return NLS_FILE.into(),
        "logos-ecology.toml" => return SETTINGS_FILE.into(),
        "logos-ecology-replicate" => return REPLICATE_VARIABLE.into(),
        _ => {}
    }
    let plain = lower
        .strip_prefix(names::LEGACY_PREFIX)
        .unwrap_or(&lower)
        .to_owned();
    if processes.iter().any(|p| p.eq_ignore_ascii_case(&plain)) {
        format!("{plain}-step")
    } else {
        plain
    }
}

/// Whether `code` includes the library's legacy file and not the new one.
pub fn uses_legacy_names(code: &str) -> bool {
    let includes = logos_syntax::structure_of([code]).includes;
    let has = |f: &str| includes.iter().any(|i| i.eq_ignore_ascii_case(f));
    has(LEGACY_NLS_FILE) && !has(NLS_FILE)
}

/// Days in a year, for models defined per year.
const YEAR_DAYS: f64 = 365.25;

// ============================================================================
// Process kinds and their inputs
// ============================================================================

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, Default,
)]
#[serde(rename_all = "kebab-case")]
pub enum ProcessKind {
    #[default]
    WindErosion,
    SoilQuality,
}

/// A named input of a process kind: what it means, its units, and the placeholder used when the
/// host doesn't map it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct InputSpec {
    pub name: String,
    pub unit: String,
    pub description: String,
    /// A placeholder NetLogo expression, not a fact about any place.
    pub default: String,
}

fn input(name: &str, unit: &str, description: &str, default: &str) -> InputSpec {
    InputSpec {
        name: name.into(),
        unit: unit.into(),
        description: description.into(),
        default: default.into(),
    }
}

impl ProcessKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::WindErosion => "wind-erosion",
            Self::SoilQuality => "soil-quality",
        }
    }

    pub fn all() -> &'static [Self] {
        &[Self::WindErosion, Self::SoilQuality]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::WindErosion => "Wind erosion",
            Self::SoilQuality => "Soil quality: regeneration and depletion by use",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::WindErosion => {
                "Soil a patch loses to the wind over a time step, in kg/m^2. The host's output mapping takes it from a variable such as topsoil."
            }
            Self::SoilQuality => {
                "The change over a time step in a patch's soil quality or resource level: regrowth toward a capacity, less what use takes. The host's output mapping adds it to the variable."
            }
        }
    }

    /// What the process's models report each step: `loss` or `change`.
    pub fn quantity(self) -> &'static str {
        match self {
            Self::WindErosion => "loss",
            Self::SoilQuality => "change",
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            Self::WindErosion => "kg/m^2 over the step",
            Self::SoilQuality => "the resource's own units over the step",
        }
    }

    /// Whether the output mapping subtracts the quantity (a loss) or adds it (a change).
    fn subtracts(self) -> bool {
        matches!(self, Self::WindErosion)
    }

    pub fn inputs(self) -> Vec<InputSpec> {
        match self {
            Self::WindErosion => vec![
                input(
                    "wind-speed",
                    "m/s",
                    "Mean wind speed over the step at 10 m, the standard anemometer height",
                    "5",
                ),
                input("step-days", "days", "Length of the time step", "1"),
                input(
                    "vegetation-cover",
                    "0 to 1",
                    "Share of the ground covered by plants or residue",
                    "0",
                ),
                input(
                    "soil-moisture",
                    "% by weight",
                    "Water in the surface soil, grams per 100 g of dry soil",
                    "0",
                ),
                input("clay", "%", "Clay content of the surface soil", "10"),
                input(
                    "grain-diameter",
                    "micrometres",
                    "Diameter of the grains or aggregates the wind moves",
                    "250",
                ),
                input(
                    "roughness-length",
                    "m",
                    "Aerodynamic roughness length of the surface",
                    "0.001",
                ),
                input(
                    "frontal-area-index",
                    "m^2/m^2",
                    "Frontal area of roughness elements (plants, stubble, clods) per area of ground, lambda",
                    "0",
                ),
                input(
                    "field-length",
                    "m",
                    "Unsheltered length of the field along the wind",
                    "400",
                ),
                input(
                    "erodibility-index",
                    "t/ac/yr",
                    "Soil erodibility index I of the Wind Erosion Equation; erosion-weq-erodibility gives it from the percent of dry soil fractions over 0.84 mm (Woodruff and Siddoway 1965, Table 1)",
                    "86",
                ),
                input(
                    "ridge-roughness-factor",
                    "0 to 1",
                    "Soil ridge roughness factor K' of the Wind Erosion Equation, 1 for a smooth field; erosion-weq-ridge-factor gives it from ridge height and spacing (Skidmore 1983, Table 1)",
                    "1",
                ),
                input(
                    "pe-index",
                    "index",
                    "Thornthwaite's annual precipitation-evaporation index P-E; erosion-thornthwaite-pe gives it from twelve months' precipitation and temperature",
                    "29",
                ),
                input(
                    "precipitation-mm",
                    "mm",
                    "Rain and irrigation over the step",
                    "40",
                ),
                input(
                    "rain-days",
                    "days",
                    "Days of the step with rain or irrigation",
                    "4",
                ),
                input(
                    "temperature-c",
                    "degrees C",
                    "Mean air temperature over the step",
                    "15",
                ),
                input(
                    "solar-radiation",
                    "MJ/m^2 a day",
                    "Mean daily solar radiation over the step",
                    "20",
                ),
                input(
                    "snow-cover",
                    "0 to 1",
                    "Share of the step with more than 25.4 mm of snow on the ground",
                    "0",
                ),
                input("sand", "%", "Sand content of the surface soil", "30"),
                input("silt", "%", "Silt content of the surface soil", "50"),
                input(
                    "organic-matter",
                    "%",
                    "Organic matter of the surface soil",
                    "1.5",
                ),
                input("caco3", "%", "Calcium carbonate of the surface soil", "0"),
                input(
                    "ridge-height",
                    "cm",
                    "Height of tillage ridges (0 for none)",
                    "0",
                ),
                input("ridge-spacing", "cm", "Spacing of tillage ridges", "100"),
                input(
                    "wind-angle",
                    "degrees",
                    "Angle of the wind to the ridges, 0 across them and 90 along them",
                    "0",
                ),
                input(
                    "random-roughness",
                    "cm",
                    "Random roughness of clods, Crr by the chain method",
                    "0",
                ),
                input(
                    "flat-residue-cover",
                    "%",
                    "Soil surface covered by flat residue",
                    "0",
                ),
                input(
                    "silhouette-area",
                    "cm^2/m^2",
                    "Silhouette of standing residue: stalks a square metre x their diameter (cm) x their height (cm)",
                    "0",
                ),
            ],
            Self::SoilQuality => vec![
                input(
                    "resource",
                    "the host's units",
                    "The patch's soil quality or resource level now",
                    "50",
                ),
                input(
                    "capacity",
                    "the host's units",
                    "The level the resource regrows toward (Janssen's carrying capacity C)",
                    "100",
                ),
                input(
                    "use",
                    "households, or use in the host's units",
                    "Use of the patch over the step, such as the households farming it",
                    "0",
                ),
                input("step-days", "days", "Length of the time step", "365.25"),
            ],
        }
    }

    fn input_spec(self, name: &str) -> Option<InputSpec> {
        self.inputs().into_iter().find(|i| i.name == name)
    }
}

// ============================================================================
// Models
// ============================================================================

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, Default,
)]
#[serde(rename_all = "kebab-case")]
pub enum ProcessModel {
    #[serde(rename = "chepil-1962")]
    Chepil1962,
    #[serde(rename = "bagnold-1941")]
    Bagnold1941,
    #[default]
    #[serde(rename = "owen-1964")]
    Owen1964,
    #[serde(rename = "kawamura-1951")]
    Kawamura1951,
    #[serde(rename = "white-1979")]
    White1979,
    #[serde(rename = "rweq-1998")]
    Rweq1998,
    #[serde(rename = "janssen-2010-reversible")]
    Janssen2010Reversible,
    #[serde(rename = "janssen-2010-hysteresis")]
    Janssen2010Hysteresis,
    #[serde(rename = "janssen-2010-irreversible")]
    Janssen2010Irreversible,
}

/// A model parameter: its Interface slider and where its default comes from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ParameterSpec {
    #[serde(flatten)]
    pub slider: SliderSpec,
    pub description: String,
    pub source: String,
}

fn param(
    name: &str,
    (min, max, default, step): (f64, f64, f64, f64),
    description: &str,
    source: &str,
) -> ParameterSpec {
    ParameterSpec {
        slider: SliderSpec::new(name, min, max, default, step),
        description: description.into(),
        source: source.into(),
    }
}

/// The parameters of the wind distribution, shared by the models that integrate over it.
fn wind_distribution_params() -> Vec<ParameterSpec> {
    vec![
        param(
            "logos-wind-bins",
            (1.0, 40.0, 20.0, 1.0),
            "Wind speeds averaged over within a step; 1 is steady wind at the step's mean",
            "Logos's numerical choice: the bins match the distribution's mean of u^3 exactly; with 20 bins and k = 2 their mean speed is 1.2% above the step's mean",
        ),
        param(
            "logos-wind-weibull-k",
            (1.0, 4.0, 2.0, 0.1),
            "Shape k of the Weibull distribution of wind speeds within a step (lower is gustier)",
            "k = 2, the Rayleigh distribution, the usual default where no fit is known; Justus and others (1978) describe fitting k from a site's wind record",
        ),
    ]
}

fn air_density_param() -> ParameterSpec {
    param(
        "logos-air-density",
        (0.9, 1.3, 1.225, 0.005),
        "Density of air, kg/m^3",
        "1.225 kg/m^3, the International Standard Atmosphere at sea level and 15 C (ICAO 1993)",
    )
}

/// The parameters of the saltation threshold, shared by the flux laws.
fn saltation_params() -> Vec<ParameterSpec> {
    vec![
        param(
            "logos-grain-density",
            (2000.0, 3000.0, 2650.0, 10.0),
            "Density of the soil grains, kg/m^3",
            "2650 kg/m^3, quartz, the usual value for mineral soil grains",
        ),
        param(
            "logos-shao-lu-an",
            (0.005, 0.03, 0.0123, 0.0001),
            "A_N in the threshold friction velocity of Shao and Lu (2000)",
            "Shao and Lu (2000): A_N = 0.0123",
        ),
        param(
            "logos-shao-lu-gamma",
            (0.0001, 0.0006, 0.0003, 0.00001),
            "gamma, the interparticle cohesion term of Shao and Lu (2000), kg/s^2",
            "Shao and Lu (2000): 3e-4 kg/s^2, within their range of 1.65e-4 to 5e-4",
        ),
        param(
            "logos-raupach-beta",
            (50.0, 250.0, 90.0, 1.0),
            "beta, the ratio of a roughness element's drag coefficient to the surface's (Raupach and others 1993)",
            "Raupach, Gillette and Leys (1993): beta of about 90",
        ),
        param(
            "logos-raupach-m",
            (0.1, 1.0, 0.5, 0.05),
            "m, the correction for the uneven stress on the surface between elements (Raupach and others 1993)",
            "Raupach, Gillette and Leys (1993): m of about 0.5",
        ),
        param(
            "logos-raupach-sigma",
            (0.5, 2.0, 1.0, 0.1),
            "sigma, the ratio of an element's basal area to its frontal area (Raupach and others 1993)",
            "Raupach, Gillette and Leys (1993): sigma of about 1 for roughly cubic elements",
        ),
    ]
}

impl ProcessModel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Chepil1962 => "chepil-1962",
            Self::Bagnold1941 => "bagnold-1941",
            Self::Owen1964 => "owen-1964",
            Self::Kawamura1951 => "kawamura-1951",
            Self::White1979 => "white-1979",
            Self::Rweq1998 => "rweq-1998",
            Self::Janssen2010Reversible => "janssen-2010-reversible",
            Self::Janssen2010Hysteresis => "janssen-2010-hysteresis",
            Self::Janssen2010Irreversible => "janssen-2010-irreversible",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::all().iter().copied().find(|m| m.as_str() == s.trim())
    }

    pub fn all() -> &'static [Self] {
        &[
            Self::Chepil1962,
            Self::Bagnold1941,
            Self::Owen1964,
            Self::Kawamura1951,
            Self::White1979,
            Self::Rweq1998,
            Self::Janssen2010Reversible,
            Self::Janssen2010Hysteresis,
            Self::Janssen2010Irreversible,
        ]
    }

    pub fn kind(self) -> ProcessKind {
        match self {
            Self::Janssen2010Reversible
            | Self::Janssen2010Hysteresis
            | Self::Janssen2010Irreversible => ProcessKind::SoilQuality,
            _ => ProcessKind::WindErosion,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Chepil1962 => {
                "Climatic factor C = 34.483 V^3 / (P-E)^2 (Chepil, Siddoway and Armbrust 1962), monthly (Woodruff and Armbrust 1968), times erodibility I and ridge roughness K'"
            }
            Self::Rweq1998 => {
                "Revised Wind Erosion Equation, RWEQ (Fryrear and others 1998; Fryrear, Chen and Lester 2001)"
            }
            Self::Bagnold1941 => "Saltation flux q = C (d/D)^1/2 (rho/g) u*^3 (Bagnold 1941)",
            Self::Owen1964 => "Saltation flux q = c (rho/g) u*^3 (1 - u*t^2/u*^2) (Owen 1964)",
            Self::Kawamura1951 => {
                "Saltation flux q = C (rho/g) (u* - u*t)(u* + u*t)^2, C = 2.78 (Kawamura 1951)"
            }
            Self::White1979 => "Saltation flux, Kawamura's form with C = 2.61 (White 1979)",
            Self::Janssen2010Reversible => {
                "Soil quality, reversible: logistic regrowth less use (Janssen 2010, gamma = 0)"
            }
            Self::Janssen2010Hysteresis => {
                "Soil quality, hysteresis: depleted soil regrows slowly (Janssen 2010, gamma = 1)"
            }
            Self::Janssen2010Irreversible => {
                "Soil quality, irreversible: depleted soil barely regrows (Janssen 2010, gamma = 2)"
            }
        }
    }

    pub fn reference(self) -> &'static str {
        match self {
            Self::Chepil1962 => {
                "Chepil, W. S., Siddoway, F. H., & Armbrust, D. V. (1962). Climatic factor for estimating wind erodibility of farm fields. Journal of Soil and Water Conservation, 17(4), 162-165. Woodruff, N. P., & Siddoway, F. H. (1965). A wind erosion equation. Soil Science Society of America Proceedings, 29(5), 602-608 (Table 1 and steps 1 to 3). Woodruff, N. P., & Armbrust, D. V. (1968). A monthly climatic factor for the wind erosion equation. Journal of Soil and Water Conservation, 23(3), 103-104. Skidmore, E. L. (1983). Wind erosion calculator: Revision of residue table. Journal of Soil and Water Conservation, 38(2), 110-112 (Table 1 and equation 3). Thornthwaite, C. W. (1931). The climates of North America according to a new classification. Geographical Review, 21, 633-655."
            }
            Self::Rweq1998 => {
                "Fryrear, D. W., Saleh, A., Bilbro, J. D., Schomberg, H. M., Stout, J. E., & Zobeck, T. M. (1998). Revised Wind Erosion Equation (RWEQ). USDA-ARS Technical Bulletin 1. Equations as given in Fryrear, D. W., Chen, W., & Lester, C. (2001). Revised wind erosion equation. Annals of Arid Zone, 40(3), 265-279 (equations 1 to 8, 15 to 18, 23 and 24)."
            }
            Self::Bagnold1941 => {
                "Bagnold, R. A. (1941). The Physics of Blown Sand and Desert Dunes. Methuen, London."
            }
            Self::Owen1964 => {
                "Owen, P. R. (1964). Saltation of uniform grains in air. Journal of Fluid Mechanics, 20(2), 225-242."
            }
            Self::Kawamura1951 => {
                "Kawamura, R. (1951). Study of sand movement by wind. Reports of the Institute of Science and Technology, University of Tokyo, 5(3-4), 95-112."
            }
            Self::White1979 => {
                "White, B. R. (1979). Soil transport by winds on Mars. Journal of Geophysical Research, 84(B9), 4643-4651."
            }
            Self::Janssen2010Reversible
            | Self::Janssen2010Hysteresis
            | Self::Janssen2010Irreversible => {
                "Janssen, M. A. (2010). Population aggregation in ancient arid environments. Ecology and Society, 15(2), 19. Equation 4, Figure 3 and Table 2."
            }
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Chepil1962 => {
                "The climatic factor C rates a climate's wind erosion as a percent of Garden City, Kansas (V = 13.5 mph, P-E = 29), from the cube of the wind over the square of Thornthwaite's annual precipitation-evaporation index P-E. Woodruff and Armbrust's monthly form uses the month's mean wind with the annual P-E. The loss is the soil's erodibility index I times the ridge roughness factor K' times C / 100, the Wind Erosion Equation's E3 = I'K'C' for a wide, unsheltered field, taken for the step's share of a year."
            }
            Self::Rweq1998 => {
                "Transport capacity Qmax = 109.8 (WF EF SCF K' COG) and critical field length s = 150.71 (WF EF SCF K' COG)^-0.3711, from the weather factor (wind above 5 m/s at 2 m, soil wetness, snow), the erodible fraction and crust factor from soil texture, ridge and random roughness, and flat residue, standing residue and crop canopy. The loss is the mean over a field of length L, Qmax (1 - exp(-(L/s)^2)) / L."
            }
            Self::Bagnold1941 => {
                "Saltation flux rises with the cube of the friction velocity u* once u* passes the threshold, with C = 1.8 for naturally graded sand and grains of diameter d against Bagnold's 250-micrometre reference."
            }
            Self::Owen1964 => {
                "Saltation flux from Owen's model of the saltation layer: the cube of u* times 1 - (u*t/u*)^2, with c = 0.25 + w/(3 u*), w the grains' settling velocity."
            }
            Self::Kawamura1951 => {
                "Saltation flux (u* - u*t)(u* + u*t)^2 from Kawamura's wind tunnel work, with C = 2.78."
            }
            Self::White1979 => {
                "Kawamura's form with White's wind tunnel constant C = 2.61, the flux most global dust models use (after Marticorena and Bergametti 1995)."
            }
            Self::Janssen2010Reversible => {
                "R grows by g_r R (1 - R/C) a year less eta times use: logistic regrowth with g_r = 0.05, fastest at half the capacity, so soil always recovers."
            }
            Self::Janssen2010Hysteresis => {
                "R grows by g_r R (R/C) (1 - R/C) a year less eta times use, with g_r = 0.0844: regrowth is fastest at two thirds of the capacity, so depleted soil recovers slowly. Janssen's default, meant to mimic erosion."
            }
            Self::Janssen2010Irreversible => {
                "R grows by g_r R (R/C)^2 (1 - R/C) a year less eta times use, with g_r = 0.1188: regrowth is fastest at three quarters of the capacity, and depleted soil hardly recovers."
            }
        }
    }

    pub fn assumptions(self) -> Vec<&'static str> {
        let flux = [
            "The flux at the field's downwind edge has reached the transport rate the wind can carry, and leaves the field evenly from its length: loss = q x step seconds / field length.",
            "Only the bare share of the ground (1 - vegetation cover) gives up soil; this scaling is Logos's, not the flux law's.",
            "u* comes from the wind at 10 m by the log law with von Karman's constant 0.4 and the input roughness length; the threshold u*t from the grain diameter (Shao and Lu 2000), soil moisture (Fecan and others 1999) and roughness elements (Raupach and others 1993), the same for every flux law so that they differ only in the flux.",
            "The rate is averaged over a Weibull distribution of wind speeds with the step's mean (wind-bins, wind-weibull-k).",
            "Supply is unlimited: crusts, aggregates and a finite depth of loose soil are not modeled.",
        ];
        let janssen = [
            "Janssen's step is a year; for other steps the yearly change is taken for the step's share of a year (an Euler step), which matches the paper only for yearly steps.",
            "Janssen's capacity C was 100 for every cell, so his eta = 0.5 is in percent of the capacity: depletion is eta x use x C / 100 a year.",
            "The regrowth rates g_r of the three cases are the paper's, chosen so that each has the same largest yearly regrowth, 1.25% of the capacity.",
            "Use depletes the soil whatever its level; the host's output mapping keeps it from going below zero (min = 0).",
        ];
        match self {
            Self::Chepil1962 => vec![
                "C is Woodruff and Armbrust's monthly factor, C_m = 34.483 V_m^3 / (P-E)_a^2: the step's mean wind as measured (in mph, not corrected to 30 ft, as they did for the monthly factor) with the annual P-E index, since they found monthly P-E ratios gave no meaningful monthly factor. For steps other than a month, the step's mean wind takes the month's place.",
                "The annual P-E index is the host's input; erosion-thornthwaite-pe computes it as the sum over twelve months of 115 (P / (T - 10))^(10/9) (Woodruff and Siddoway 1965), P in inches and T in degrees F, with P at least 0.5 inch and T at least 28.4 F as the index is usually computed for the WEQ's C (the papers here don't give the floors).",
                "The loss is the WEQ's E3 = I'K'C' on level land (I' = I): the field length and vegetation steps (E4, E5) are a chart and a lookup table in Woodruff and Siddoway (1965) and Skidmore, Fisher and Woodruff (1970), with no published equations, and are not modeled; Logos scales the loss by the bare share of the ground (1 - vegetation cover) in their place.",
                "erosion-weq-ridge-factor reads K' from Skidmore's (1983) Table 1 at the nearest listed ridge spacing and the nearest whole inch of ridge height; under half an inch is a smooth field (K' = 1), and ridges taller than the table lists for a spacing take its last value, 0.8 (an extension of the table, not in the paper).",
                "erosion-weq-vegetative-cover gives the WEQ's equivalent vegetative cover V from flat small grain residue by Skidmore's (1983) equation 3, fitted over 0 to 3,000 lb/acre and kept within that range; no model here uses V yet, since E5 isn't modeled.",
                "E is tons per acre a year: the step takes its share of a year, and 1 short ton per acre is 0.22417 kg/m^2.",
            ],
            Self::Rweq1998 => vec![
                "The weather factor sums U2 (U2 - Ut)^2 over the winds above the threshold Ut (5 m/s at 2 m); the wind speeds are this library's Weibull bins (wind-bins, wind-weibull-k) rather than RWEQ's 500 probability values, and the 10 m wind is brought to 2 m by the log law with the input roughness length (the paper doesn't give its conversion). Calm periods are not separated.",
                "RWEQ's periods are normally 15 days: a longer step is split into equal periods of at most 15 days, each with the step's weather spread evenly, and their losses added.",
                "Soil wetness SW = (ETp - R Rd/Nd) / ETp, kept within 0 to 1 (1 with no rain), with ETp = 0.00162 (SR/58.5)(T + 17.8), SR the period's solar radiation in cal/cm^2 (Samani and Pessarakli 1986, as the paper gives it).",
                "Air density is air-density; RWEQ's own formula from elevation and temperature isn't in the paper.",
                "The erodible fraction EF comes from texture (equation 6), kept within 0 to 1; the crust factor SCF is 1 when clay is under 5%, and doesn't track rain since tillage.",
                "Roughness K' = exp(1.86 Krmod - 2.41 Krmod^0.934 - 0.124 Crr), Krmod = Rc Kr, Kr = 4 RH^2/RS (equations 8, 10, 11); roughness doesn't decay with rain here (the host can lower the inputs).",
                "COG = SLRf SLRs SLRc with the vegetation cover input taken as the crop canopy cc (equations 15, 16, 18); flat residue and standing silhouette are their own inputs.",
                "The loss is the mean over the upwind field of length L, Q(L)/L, as the paper computes average soil loss from mass transport.",
                "Wind barriers, hills and the changes in roughness, residue and crust that RWEQ's management files track are not modeled.",
            ],
            Self::Bagnold1941 | Self::Owen1964 | Self::Kawamura1951 | Self::White1979 => {
                flux.to_vec()
            }
            Self::Janssen2010Reversible
            | Self::Janssen2010Hysteresis
            | Self::Janssen2010Irreversible => janssen.to_vec(),
        }
    }

    pub fn inputs(self) -> &'static [&'static str] {
        const FLUX: &[&str] = &[
            "wind-speed",
            "step-days",
            "vegetation-cover",
            "soil-moisture",
            "clay",
            "grain-diameter",
            "roughness-length",
            "frontal-area-index",
            "field-length",
        ];
        match self {
            Self::Chepil1962 => &[
                "wind-speed",
                "step-days",
                "vegetation-cover",
                "erodibility-index",
                "ridge-roughness-factor",
                "pe-index",
            ],
            Self::Rweq1998 => &[
                "wind-speed",
                "step-days",
                "vegetation-cover",
                "roughness-length",
                "field-length",
                "precipitation-mm",
                "rain-days",
                "temperature-c",
                "solar-radiation",
                "snow-cover",
                "sand",
                "silt",
                "clay",
                "organic-matter",
                "caco3",
                "ridge-height",
                "ridge-spacing",
                "wind-angle",
                "random-roughness",
                "flat-residue-cover",
                "silhouette-area",
            ],
            Self::Bagnold1941 | Self::Owen1964 | Self::Kawamura1951 | Self::White1979 => FLUX,
            Self::Janssen2010Reversible
            | Self::Janssen2010Hysteresis
            | Self::Janssen2010Irreversible => &["resource", "capacity", "use", "step-days"],
        }
    }

    pub fn parameters(self) -> Vec<ParameterSpec> {
        let mut out = Vec::new();
        if self.is_flux_law() || self == Self::Rweq1998 {
            out.extend(wind_distribution_params());
            out.push(air_density_param());
        }
        if self.is_flux_law() {
            out.extend(saltation_params());
        }
        match self {
            Self::Rweq1998 => out.push(param(
                "logos-rweq-threshold",
                (3.0, 8.0, 5.0, 0.1),
                "Threshold wind speed at 2 m, m/s",
                "Fryrear, Chen and Lester (2001), equation 1: assume 5 m/s",
            )),
            Self::Bagnold1941 => out.push(param(
                "logos-bagnold-c",
                (1.5, 2.8, 1.8, 0.1),
                "Bagnold's C: 1.5 for nearly uniform sand, 1.8 for naturally graded sand, 2.8 for poorly sorted sand",
                "Bagnold (1941): 1.8 for naturally graded sand",
            )),
            Self::Kawamura1951 => out.push(param(
                "logos-kawamura-c",
                (1.0, 4.0, 2.78, 0.01),
                "Kawamura's C",
                "Kawamura (1951): 2.78",
            )),
            Self::White1979 => out.push(param(
                "logos-white-c",
                (1.0, 4.0, 2.61, 0.01),
                "White's C",
                "White (1979): 2.61",
            )),
            Self::Janssen2010Reversible
            | Self::Janssen2010Hysteresis
            | Self::Janssen2010Irreversible => out.push(param(
                "logos-janssen-eta",
                (0.0, 2.0, 0.5, 0.05),
                "Depletion a year per unit of use, in percent of the capacity",
                "Janssen (2010), Table 2: 0.5 a year per household",
            )),
            _ => {}
        }
        out
    }

    /// Whether this is a saltation flux law, which share the threshold and the field loss.
    pub fn is_flux_law(self) -> bool {
        matches!(
            self,
            Self::Bagnold1941 | Self::Owen1964 | Self::Kawamura1951 | Self::White1979
        )
    }

    /// Janssen's degradation factor gamma and regrowth rate g_r for the three cases.
    fn janssen_case(self) -> Option<(u32, f64)> {
        match self {
            Self::Janssen2010Reversible => Some((0, 0.05)),
            Self::Janssen2010Hysteresis => Some((1, 0.0844)),
            Self::Janssen2010Irreversible => Some((2, 0.1188)),
            _ => None,
        }
    }

    /// The body of `logos-<process>-rate-<model>`, with `{p}` the process name.
    fn rate_body(self, p: &str) -> String {
        let flux = |call: &str| {
            format!(
                "  let d logos-{p}-in-grain-diameter\n  \
                 let ut logos-erosion-threshold d logos-{p}-in-soil-moisture logos-{p}-in-clay logos-{p}-in-frontal-area-index\n  \
                 let z0 logos-{p}-in-roughness-length\n  \
                 let fall logos-erosion-fall-velocity d\n  \
                 let q mean map [ u -> {call} ] logos-erosion-wind-bins logos-{p}-in-wind-speed\n  \
                 report logos-{p}-field-loss q\n"
            )
        };
        let ustar = "(logos-erosion-friction-velocity u z0)";
        match self {
            Self::Chepil1962 => format!(
                "  let c logos-erosion-climatic-factor logos-{p}-in-wind-speed logos-{p}-in-pe-index\n  \
                 ; E3 = I x K' x C / 100 (t/ac/yr) for the step's share of a year, in kg/m^2, on the bare ground\n  \
                 let k max (list 0 logos-{p}-in-ridge-roughness-factor)\n  \
                 report logos-{p}-in-erodibility-index * k * (c / 100) * (logos-{p}-in-step-days / {YEAR_DAYS}) * 0.22417 * logos-{p}-bare\n"
            ),
            Self::Rweq1998 => format!(
                "  ; RWEQ's periods are at most 15 days: the step is split into equal periods.\n  \
                 let days max (list 0 logos-{p}-in-step-days)\n  \
                 let periods max (list 1 ceiling (days / 15))\n  \
                 let nd days / periods\n  \
                 if nd <= 0 [ report 0 ]\n  \
                 ; Weather factor WF = Wf (rho / g) SW SD, Wf = mean of U2 (U2 - Ut)^2 x Nd (equations 1 to 3)\n  \
                 let z0 max (list 0.000001 min (list 1 logos-{p}-in-roughness-length))\n  \
                 let to-2m ln (2 / z0) / ln (10 / z0)\n  \
                 let ut logos-rweq-threshold\n  \
                 let wv mean map [ u -> logos-erosion-rweq-wind-value (u * to-2m) ut ] logos-erosion-wind-bins logos-{p}-in-wind-speed\n  \
                 let share nd / days\n  \
                 let sw logos-erosion-rweq-soil-wetness (logos-{p}-in-precipitation-mm * share) (logos-{p}-in-rain-days * share) logos-{p}-in-temperature-c (logos-{p}-in-solar-radiation * nd) nd\n  \
                 let sd 1 - max (list 0 min (list 1 logos-{p}-in-snow-cover))\n  \
                 let wf wv * nd * (logos-air-density / 9.81) * sw * sd\n  \
                 ; Soil (equations 6 and 7), roughness (8, 10, 11) and crop factors (15, 16, 18)\n  \
                 let clay logos-{p}-in-clay\n  \
                 let om logos-{p}-in-organic-matter\n  \
                 let ef logos-erosion-rweq-erodible-fraction logos-{p}-in-sand logos-{p}-in-silt clay om logos-{p}-in-caco3\n  \
                 let scf ifelse-value clay < 5 [ 1 ] [ 1 / (1 + 0.0066 * clay ^ 2 + 0.021 * om ^ 2) ]\n  \
                 let k logos-erosion-rweq-roughness logos-{p}-in-ridge-height logos-{p}-in-ridge-spacing logos-{p}-in-wind-angle logos-{p}-in-random-roughness\n  \
                 let cc max (list 0 min (list 1 logos-{p}-in-vegetation-cover))\n  \
                 let cog exp (-0.0438 * max (list 0 logos-{p}-in-flat-residue-cover)) * exp (-0.0344 * (max (list 0 logos-{p}-in-silhouette-area)) ^ 0.6413) * exp (-5.614 * cc ^ 0.7366)\n  \
                 report periods * logos-erosion-rweq-field-loss (wf * ef * scf * k * cog) logos-{p}-in-field-length\n"
            ),
            Self::Bagnold1941 => flux(&format!("logos-erosion-bagnold-flux {ustar} ut d")),
            Self::Owen1964 => flux(&format!("logos-erosion-owen-flux {ustar} ut fall")),
            Self::Kawamura1951 => flux(&format!(
                "logos-erosion-kawamura-flux logos-kawamura-c {ustar} ut"
            )),
            Self::White1979 => flux(&format!(
                "logos-erosion-kawamura-flux logos-white-c {ustar} ut"
            )),
            Self::Janssen2010Reversible
            | Self::Janssen2010Hysteresis
            | Self::Janssen2010Irreversible => {
                let (gamma, gr) = self.janssen_case().unwrap_or((1, 0.0844));
                format!("  report logos-{p}-janssen {gamma} {gr}\n")
            }
        }
    }
}

// ============================================================================
// Settings
// ============================================================================

/// Where a process's result goes in the host model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct OutputMapping {
    /// The patch variable the result changes.
    pub variable: String,
    /// NetLogo expression: the variable's change per unit of the result (a loss is subtracted,
    /// a change added).
    #[serde(default = "default_scale")]
    pub scale: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
}

fn default_scale() -> String {
    "1".into()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct ProcessConfig {
    pub kind: ProcessKind,
    /// The model the process runs.
    pub model: ProcessModel,
    /// More models compiled in, to switch with the chooser `logos-<process>-model` or compare in
    /// a tournament.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<ProcessModel>,
    /// Input name to a NetLogo patch reporter giving it in the input's units.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub inputs: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<OutputMapping>,
    /// Slider defaults other than the sourced ones.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub parameters: BTreeMap<String, f64>,
}

impl Default for ProcessConfig {
    fn default() -> Self {
        Self {
            kind: ProcessKind::WindErosion,
            model: ProcessModel::Owen1964,
            models: Vec::new(),
            inputs: BTreeMap::new(),
            output: None,
            parameters: BTreeMap::new(),
        }
    }
}

impl ProcessConfig {
    pub fn starter(model: ProcessModel) -> Self {
        Self {
            kind: model.kind(),
            model,
            ..Self::default()
        }
    }

    /// The models compiled in, the chosen one first.
    pub fn active_models(&self) -> Vec<ProcessModel> {
        let mut out = vec![self.model];
        for &m in &self.models {
            if !out.contains(&m) {
                out.push(m);
            }
        }
        out
    }

    pub fn is_multi_model(&self) -> bool {
        self.active_models().len() > 1
    }

    /// The inputs the models compiled in read, in the kind's order.
    pub fn used_inputs(&self) -> Vec<InputSpec> {
        let models = self.active_models();
        self.kind
            .inputs()
            .into_iter()
            .filter(|i| models.iter().any(|m| m.inputs().contains(&i.name.as_str())))
            .collect()
    }

    /// The NetLogo expression for an input: the host's mapping, or the kind's placeholder.
    pub fn input_expr(&self, name: &str) -> String {
        self.inputs
            .get(name)
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .or_else(|| self.kind.input_spec(name).map(|i| i.default))
            .unwrap_or_else(|| "0".into())
    }

    /// The inputs the host hasn't mapped, which run on their placeholders.
    pub fn unmapped_inputs(&self) -> Vec<String> {
        self.used_inputs()
            .into_iter()
            .filter(|i| !self.inputs.contains_key(&i.name))
            .map(|i| i.name)
            .collect()
    }

    fn validate(&self, name: &str) -> Result<(), String> {
        for m in self.active_models() {
            if m.kind() != self.kind {
                return Err(format!(
                    "process {name} is {} but model {} is {}",
                    self.kind.as_str(),
                    m.as_str(),
                    m.kind().as_str()
                ));
            }
        }
        let known: Vec<String> = self.kind.inputs().into_iter().map(|i| i.name).collect();
        for k in self.inputs.keys() {
            if !known.contains(k) {
                return Err(format!(
                    "process {name}: {} has no input {k}; its inputs are {}",
                    self.kind.as_str(),
                    known.join(", ")
                ));
            }
        }
        if let Some(o) = &self.output
            && o.variable.trim().is_empty()
        {
            return Err(format!("process {name}: the output needs a variable"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct EcologySettings {
    pub processes: BTreeMap<String, ProcessConfig>,
    /// Names given otherwise because the model already used them: the usual name, then
    /// the one given.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub names: BTreeMap<String, String>,
    /// Whether these are the settings of a legacy model (`logos-ecology.toml`),
    /// whose names start `logos-`.
    #[serde(skip)]
    #[schemars(skip)]
    pub legacy: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum EcologyError {
    #[error("cannot read {0}: {1}")]
    Read(String, std::io::Error),
    #[error("cannot write {0}: {1}")]
    Write(String, std::io::Error),
    #[error("invalid {SETTINGS_FILE}: {0}")]
    Toml(String),
}

impl EcologySettings {
    pub fn starter(process: &str, model: ProcessModel) -> Self {
        let mut processes = BTreeMap::new();
        processes.insert(process.to_owned(), ProcessConfig::starter(model));
        Self {
            processes,
            ..Self::default()
        }
    }

    /// The settings file: [`SETTINGS_FILE`], or [`LEGACY_SETTINGS_FILE`] for a legacy model.
    pub fn settings_file(&self) -> &'static str {
        if self.legacy {
            LEGACY_SETTINGS_FILE
        } else {
            SETTINGS_FILE
        }
    }

    /// The generated code's file, which the model includes.
    pub fn nls_file(&self) -> &'static str {
        if self.legacy {
            LEGACY_NLS_FILE
        } else {
            NLS_FILE
        }
    }

    /// The settings a model uses, as its include says ([`uses_legacy_names`]).
    pub fn load_for(dir: &Path, code: &str) -> Result<Option<Self>, EcologyError> {
        Self::load_file(dir, uses_legacy_names(code))
    }

    /// Every name the generator could write for these processes: with all their kind's models
    /// compiled in.
    pub fn legacy_universe(&self) -> Vec<String> {
        let mut all = self.clone();
        for cfg in all.processes.values_mut() {
            cfg.models = ProcessModel::all()
                .iter()
                .copied()
                .filter(|m| m.kind() == cfg.kind)
                .collect();
        }
        let mut text = generate_legacy_nls(self);
        text.push_str(&generate_legacy_nls(&all));
        for s in all.legacy_sliders() {
            text.push_str(&format!(" {}", s.name));
        }
        for p in all.processes.keys() {
            text.push_str(&format!(" logos-{p}-model"));
        }
        for v in all.legacy_patch_vars() {
            text.push_str(&format!(" {v}"));
        }
        text.push_str(" logos-ecology.nls logos-ecology.toml");
        names::legacy_names(&text)
    }

    fn default_names(&self) -> Vec<(String, String)> {
        let processes: Vec<String> = self.processes.keys().cloned().collect();
        self.legacy_universe()
            .into_iter()
            .map(|old| {
                let new = new_name(&old, &processes);
                (old, new)
            })
            .collect()
    }

    /// Legacy names to the names the generated code and the model use: none for a legacy model, and
    /// otherwise [`new_name`]'s with [`Self::names`]' overrides.
    pub fn name_map(&self) -> NameMap {
        if self.legacy {
            return NameMap::identity();
        }
        NameMap::from_pairs(self.default_names().into_iter().map(|(old, new)| {
            let given = self.names.get(&new).cloned().unwrap_or(new);
            (old, given)
        }))
    }

    /// Checks the new names against the model's own, giving any it uses the first process's
    /// name before it, or says which name is taken.
    pub fn resolve_names(&mut self, model: &Nlogox) -> Result<(), String> {
        if self.legacy {
            return Ok(());
        }
        let code = model.code().unwrap_or_default();
        let included = logos_syntax::structure_of([code.as_str()])
            .includes
            .iter()
            .any(|i| i.eq_ignore_ascii_case(NLS_FILE));
        let ours: BTreeSet<String> = if included {
            self.name_map()
                .pairs()
                .iter()
                .map(|(_, n)| n.to_ascii_lowercase())
                .collect()
        } else {
            BTreeSet::new()
        };
        let taken = names::model_names(model, &[], &ours);
        let prefix = self
            .processes
            .keys()
            .next()
            .cloned()
            .unwrap_or_else(|| "process".into());
        let mut overrides = self.names.clone();
        names::resolve(
            &self.default_names(),
            &taken,
            &prefix,
            &mut overrides,
            "ecological process library",
        )?;
        self.names = overrides;
        Ok(())
    }

    pub fn parse(text: &str) -> Result<Self, EcologyError> {
        toml::from_str(text).map_err(|e| EcologyError::Toml(e.to_string()))
    }

    pub fn to_toml(&self) -> String {
        let body = toml::to_string_pretty(self).unwrap_or_default();
        format!(
            "# The ecological process library's settings ({}).\n\
             # Plain NetLogo 7.0.4 code is generated in {}; see `ecology.list_models` for\n\
             # each model's inputs, parameters, references and assumptions.\n\n{body}",
            self.settings_file(),
            self.nls_file()
        )
    }

    /// The settings in [`SETTINGS_FILE`].
    pub fn load(dir: &Path) -> Result<Option<Self>, EcologyError> {
        Self::load_file(dir, false)
    }

    fn load_file(dir: &Path, legacy: bool) -> Result<Option<Self>, EcologyError> {
        let path = dir.join(if legacy {
            LEGACY_SETTINGS_FILE
        } else {
            SETTINGS_FILE
        });
        if !path.is_file() {
            return Ok(None);
        }
        let text = std::fs::read_to_string(&path)
            .map_err(|e| EcologyError::Read(path.display().to_string(), e))?;
        let mut s = Self::parse(&text)?;
        s.legacy = legacy;
        Ok(Some(s))
    }

    pub fn save(&self, dir: &Path) -> Result<(), EcologyError> {
        let path = dir.join(self.settings_file());
        let tmp = path.with_extension("logos-tmp");
        std::fs::write(&tmp, self.to_toml())
            .and_then(|_| std::fs::rename(&tmp, &path))
            .map_err(|e| EcologyError::Write(path.display().to_string(), e))
    }

    /// Checks process names, model kinds and input names.
    pub fn validate(&self) -> Result<(), String> {
        for (name, cfg) in &self.processes {
            if sanitize_ident(name) != *name {
                return Err(format!(
                    "process name {name:?} must be a NetLogo name in lower case, such as {}",
                    sanitize_ident(name)
                ));
            }
            cfg.validate(name)?;
        }
        Ok(())
    }

    /// The parameters' sliders across all processes, without repeats, with the settings'
    /// defaults where they give one, by the names the model uses.
    pub fn required_sliders(&self) -> Vec<SliderSpec> {
        let map = self.name_map();
        self.legacy_sliders()
            .into_iter()
            .map(|mut s| {
                s.name = map.name(&s.name);
                s
            })
            .collect()
    }

    /// [`Self::required_sliders`] by the generator's names; a value in the settings is found
    /// by either name.
    fn legacy_sliders(&self) -> Vec<SliderSpec> {
        let mut out: Vec<SliderSpec> = Vec::new();
        for cfg in self.processes.values() {
            for m in cfg.active_models() {
                for p in m.parameters() {
                    let mut s = p.slider;
                    let plain = new_name(&s.name, &[]);
                    let given = self.names.get(&plain).cloned().unwrap_or(plain);
                    if let Some(&v) = cfg.parameters.get(&s.name).or(cfg.parameters.get(&given)) {
                        s.default = v;
                    }
                    if !out.iter().any(|o| o.name == s.name) {
                        out.push(s);
                    }
                }
            }
        }
        out
    }

    /// The observer reporters a run can record, by the names the model uses.
    pub fn observer_reporters(&self) -> Vec<String> {
        let map = self.name_map();
        let mut out = Vec::new();
        for (p, cfg) in &self.processes {
            let q = cfg.kind.quantity();
            out.push(map.name(&format!("logos-{p}-cumulative-{q}")));
            out.push(map.name(&format!("logos-{p}-mean-{q}")));
        }
        out
    }

    /// The patch variables the processes keep, by the names the model uses.
    pub fn patch_vars(&self) -> Vec<String> {
        let map = self.name_map();
        self.legacy_patch_vars()
            .iter()
            .map(|v| map.name(v))
            .collect()
    }

    fn legacy_patch_vars(&self) -> Vec<String> {
        self.processes
            .iter()
            .map(|(p, cfg)| format!("logos-{p}-{}", cfg.kind.quantity()))
            .collect()
    }

    /// A process's model chooser, by the name the model uses.
    pub fn chooser(&self, process: &str) -> String {
        self.name_map().name(&format!("logos-{process}-model"))
    }

    /// The variable that numbers a tournament's replicates, by the name the model uses.
    pub fn replicate_variable(&self) -> String {
        self.name_map().name(LEGACY_REPLICATE)
    }
}

// ============================================================================
// Code generation
// ============================================================================

const WIND_HELPERS_NLS: &str = r#"; --- Wind erosion helpers ---

to-report logos-erosion-wind-bins [ mean-speed ]
  ; Wind speeds over a step whose mean wind is mean-speed: the middles of logos-wind-bins
  ; equal-probability bins of a Weibull distribution with shape logos-wind-weibull-k, scaled so
  ; that the mean of their cubes is the distribution's, mean-speed^3 G(1 + 3/k) / G(1 + 1/k)^3,
  ; since wind erosion goes with the cube of the wind. (Their mean then comes out slightly above
  ; mean-speed: 1.2% with 20 bins and k = 2.) One bin is steady wind.
  let n max (list 1 round logos-wind-bins)
  if n = 1 or mean-speed <= 0 [ report (list max (list 0 mean-speed)) ]
  let k max (list 0.5 logos-wind-weibull-k)
  let qs map [ i -> (0 - ln (1 - (i + 0.5) / n)) ^ (1 / k) ] range n
  let m mean qs
  let unit-bins map [ x -> x / m ] qs
  let cube (logos-erosion-gamma (1 + 3 / k)) / (logos-erosion-gamma (1 + 1 / k)) ^ 3
  let s (cube / mean map [ x -> x ^ 3 ] unit-bins) ^ (1 / 3)
  report map [ x -> mean-speed * s * x ] unit-bins
end

to-report logos-erosion-gamma [ x ]
  ; The gamma function for x >= 0.5 (Lanczos approximation, g = 7, nine coefficients).
  let c [ 0.99999999999980993 676.5203681218851 -1259.1392167224028 771.32342877765313 -176.61502916214059 12.507343278686905 -0.13857109526572012 0.0000099843695780195716 0.00000015056327351493116 ]
  let y x - 1
  let a first c
  foreach range 8 [ i -> set a a + item (i + 1) c / (y + i + 1) ]
  let t y + 7.5
  report sqrt (2 * pi) * t ^ (y + 0.5) * exp (0 - t) * a
end
"#;

const SALTATION_NLS: &str = r#"; --- Saltation helpers ---

to-report logos-erosion-friction-velocity [ u10 z0 ]
  ; Friction velocity u* (m/s) from the wind at 10 m by the log law, von Karman's constant 0.4.
  let z max (list 0.000001 min (list 1 z0))
  report 0.4 * max (list 0 u10) / ln (10 / z)
end

to-report logos-erosion-threshold [ d-um moisture clay lambda ]
  ; Threshold friction velocity u*t (m/s). Dry and smooth from the grain diameter (Shao and Lu
  ; 2000): sqrt (A_N (rho_p / rho_a g d + gamma / (rho_a d))). Raised by soil moisture above
  ; what the clay holds (Fecan, Marticorena and Bergametti 1999), w' = 0.0014 clay^2 + 0.17 clay,
  ; by sqrt (1 + 1.21 (w - w')^0.68). Raised by roughness elements of frontal area index lambda
  ; (Raupach, Gillette and Leys 1993) by sqrt ((1 - m sigma lambda) (1 + m beta lambda)), with
  ; lambda kept below where that factor peaks.
  let d max (list 1 d-um) * 0.000001
  let dry sqrt (logos-shao-lu-an * ((logos-grain-density / logos-air-density) * 9.81 * d + logos-shao-lu-gamma / (logos-air-density * d)))
  let w-min 0.0014 * clay ^ 2 + 0.17 * clay
  let f-w ifelse-value moisture > w-min [ sqrt (1 + 1.21 * (moisture - w-min) ^ 0.68) ] [ 1 ]
  let a logos-raupach-m * logos-raupach-sigma
  let b logos-raupach-m * logos-raupach-beta
  let l max (list 0 min (list lambda ((b - a) / (2 * a * b))))
  let f-r sqrt ((1 - a * l) * (1 + b * l))
  report dry * f-w * f-r
end

to-report logos-erosion-fall-velocity [ d-um ]
  ; Settling velocity (m/s) of a natural grain in air (Ferguson and Church 2004, C1 = 18,
  ; C2 = 1), with air's kinematic viscosity at 15 C, 1.46e-5 m^2/s.
  let d max (list 1 d-um) * 0.000001
  let r logos-grain-density / logos-air-density - 1
  report r * 9.81 * d ^ 2 / (18 * 0.0000146 + sqrt (0.75 * r * 9.81 * d ^ 3))
end
"#;

const BAGNOLD_NLS: &str = r#"to-report logos-erosion-bagnold-flux [ ustar ustar-t d-um ]
  ; Bagnold (1941): q = C (d / 250 micrometres)^(1/2) (rho / g) u*^3 above the threshold, kg/m/s.
  if ustar <= ustar-t [ report 0 ]
  report logos-bagnold-c * sqrt (d-um / 250) * (logos-air-density / 9.81) * ustar ^ 3
end
"#;

const OWEN_NLS: &str = r#"to-report logos-erosion-owen-flux [ ustar ustar-t fall ]
  ; Owen (1964): q = (0.25 + w / (3 u*)) (rho / g) u*^3 (1 - (u*t / u*)^2), kg/m/s.
  if ustar <= ustar-t [ report 0 ]
  report (0.25 + fall / (3 * ustar)) * (logos-air-density / 9.81) * ustar ^ 3 * (1 - (ustar-t / ustar) ^ 2)
end
"#;

const KAWAMURA_NLS: &str = r#"to-report logos-erosion-kawamura-flux [ c ustar ustar-t ]
  ; Kawamura (1951), and White (1979) with his C: q = C (rho / g) (u* - u*t) (u* + u*t)^2, kg/m/s.
  if ustar <= ustar-t [ report 0 ]
  report c * (logos-air-density / 9.81) * (ustar - ustar-t) * (ustar + ustar-t) ^ 2
end
"#;

const CHEPIL_NLS: &str = r#"to-report logos-erosion-thornthwaite-pe [ precip-mm-12 temp-c-12 ]
  ; Thornthwaite's (1931) annual precipitation-evaporation index P-E from twelve months'
  ; precipitation (mm) and mean temperature (C): the sum of 115 (P / (T - 10))^(10/9), P in
  ; inches and T in degrees F (Woodruff and Siddoway 1965), with P at least 0.5 inch and T at
  ; least 28.4 F, as the index is usually computed for the WEQ's climatic factor.
  report sum (map [ [ p-mm t-c ] -> 115 * (max (list 0.5 (p-mm / 25.4)) / (max (list 28.4 (t-c * 1.8 + 32)) - 10)) ^ (10 / 9) ] precip-mm-12 temp-c-12)
end

to-report logos-erosion-climatic-factor [ u-mean p-e ]
  ; Chepil, Siddoway and Armbrust (1962): C = 34.483 V^3 / (P-E)^2, a percent of Garden City,
  ; Kansas; Woodruff and Armbrust (1968) take V as the month's mean wind (mph) with the annual
  ; P-E for a monthly factor.
  let v max (list 0 u-mean) * 2.23694
  report 34.483 * v ^ 3 / (max (list 1 p-e)) ^ 2
end

to-report logos-erosion-weq-erodibility [ percent-over-084 ]
  ; Soil erodibility I (tons per acre a year) for a percent of dry soil fractions over 0.84 mm,
  ; interpolated in Woodruff and Siddoway's (1965) Table 1. For a fully crusted surface I is, on
  ; average, about a sixth of this.
  let table [ 310 310 250 220 195 180 170 160 150 140 134 131 128 125 121 117 113 109 106 102 98 95 92 90 88 86 83 81 79 76 74 72 71 69 67 65 63 62 60 58 56 54 52 51 50 48 47 45 43 41 38 36 33 31 29 27 25 24 23 22 21 20 19 18 17 16 16 15 14 13 12 11 10 8 7 6 4 3 3 2 2 ]
  let x max (list 1 min (list 80 percent-over-084))
  let i floor x
  if i >= 80 [ report last table ]
  report item i table + (x - i) * (item (i + 1) table - item i table)
end

to-report logos-erosion-weq-ridge-factor [ height-in spacing-in ]
  ; Soil ridge roughness factor K' for ridges height-in high and spacing-in apart (inches), from
  ; Skidmore's (1983) Table 1, at the nearest listed spacing and the nearest whole inch of
  ; height. Under half an inch is a smooth field, 1. Ridges taller than the table lists for a
  ; spacing take its last value, 0.8 (not in the paper).
  if height-in < 0.5 or spacing-in <= 0 [ report 1 ]
  let spacings [ 1 2 4 6 8 10 12 14 16 18 20 22 24 26 28 30 32 34 36 38 40 42 44 46 48 ]
  let rows [
    [ 0.5 0.8 ]
    [ 0.5 0.6 0.8 ]
    [ 0.6 0.5 0.7 0.8 ]
    [ 0.7 0.5 0.6 0.8 ]
    [ 0.8 0.5 0.5 0.6 0.8 ]
    [ 0.8 0.6 0.5 0.6 0.8 ]
    [ 0.9 0.6 0.5 0.5 0.7 0.8 ]
    [ 0.9 0.6 0.5 0.5 0.6 0.8 ]
    [ 0.9 0.6 0.5 0.5 0.6 0.7 0.8 ]
    [ 0.9 0.7 0.5 0.5 0.5 0.6 0.8 ]
    [ 0.9 0.7 0.5 0.5 0.5 0.6 0.8 ]
    [ 0.9 0.7 0.6 0.5 0.5 0.6 0.7 0.8 ]
    [ 0.9 0.7 0.6 0.5 0.5 0.6 0.7 0.8 ]
    [ 0.9 0.8 0.6 0.5 0.5 0.5 0.6 0.8 ]
    [ 0.9 0.8 0.6 0.5 0.5 0.5 0.6 0.7 0.8 ]
    [ 0.9 0.8 0.6 0.5 0.5 0.5 0.6 0.7 0.8 ]
    [ 1 0.8 0.6 0.5 0.5 0.5 0.6 0.6 0.8 ]
    [ 1 0.8 0.6 0.5 0.5 0.5 0.5 0.6 0.7 0.8 ]
    [ 1 0.8 0.6 0.5 0.5 0.5 0.5 0.6 0.7 0.8 ]
    [ 1 0.8 0.6 0.6 0.5 0.5 0.5 0.6 0.7 0.8 ]
    [ 1 0.8 0.7 0.6 0.5 0.5 0.5 0.6 0.7 0.8 ]
    [ 1 0.9 0.7 0.6 0.5 0.5 0.5 0.6 0.6 0.7 0.8 ]
    [ 1 0.9 0.7 0.6 0.5 0.5 0.5 0.5 0.6 0.7 0.8 ]
    [ 1 0.9 0.7 0.6 0.5 0.5 0.5 0.5 0.6 0.7 0.8 ]
    [ 1 0.9 0.7 0.6 0.5 0.5 0.5 0.5 0.6 0.7 0.8 ]
  ]
  let gaps map [ s -> abs (s - spacing-in) ] spacings
  let row item (position (min gaps) gaps) rows
  let h max (list 1 round height-in)
  report item (min (list (h - 1) (length row - 1))) row
end

to-report logos-erosion-weq-vegetative-cover [ fsg-lb ]
  ; The WEQ's equivalent vegetative cover V (lb/acre) from flat small grain residue (lb/acre):
  ; V = -0.0967 + 1.9119 F + 1.8240 F^2 - 0.2865 F^3, F and V in 1,000 lb/acre (Skidmore 1983,
  ; equation 3), fitted over 0 to 3,000 lb/acre; F is kept within that range.
  let f max (list 0 min (list 3 (fsg-lb / 1000)))
  report max (list 0 (1000 * (-0.0967 + 1.9119 * f + 1.8240 * f ^ 2 - 0.2865 * f ^ 3)))
end
"#;

const RWEQ_NLS: &str = r#"to-report logos-erosion-rweq-wind-value [ u2 ut ]
  ; RWEQ's wind value U2 (U2 - Ut)^2 for a wind at 2 m above the threshold Ut (equation 1).
  if u2 <= ut [ report 0 ]
  report u2 * (u2 - ut) ^ 2
end

to-report logos-erosion-rweq-soil-wetness [ rain rain-days temp-c solar-mj nd ]
  ; RWEQ's soil wetness SW = (ETp - R Rd / Nd) / ETp (equation 4), with ETp = 0.00162 (SR / 58.5)
  ; (T + 17.8) (equation 5, Samani and Pessarakli 1986), SR the period's solar radiation in
  ; cal/cm^2. 1 with no rain; 0 when more rain falls than can evaporate.
  if rain <= 0 [ report 1 ]
  let et 0.00162 * ((solar-mj / 0.04184) / 58.5) * (temp-c + 17.8)
  if et <= 0 [ report 0 ]
  report max (list 0 min (list 1 ((et - rain * rain-days / nd) / et)))
end

to-report logos-erosion-rweq-erodible-fraction [ sand silt clay om caco3 ]
  ; RWEQ's erodible fraction from soil properties (equation 6), within 0 to 1.
  let ef (29.09 + 0.31 * sand + 0.17 * silt + 0.33 * sand / max (list 0.1 clay) - 2.59 * om - 0.95 * caco3) / 100
  report max (list 0 min (list 1 ef))
end

to-report logos-erosion-rweq-roughness [ ridge-height ridge-spacing angle crr ]
  ; RWEQ's soil roughness factor K' = exp (1.86 Krmod - 2.41 Krmod^0.934 - 0.124 Crr), Krmod =
  ; Rc Kr, Kr = 4 RH^2 / RS (cm), Rc = 1 - 0.00032 A - 0.000349 A^2 + 0.00000258 A^3 (equations
  ; 8, 10 and 11).
  let kr ifelse-value ridge-spacing > 0 [ 4 * ridge-height ^ 2 / ridge-spacing ] [ 0 ]
  let a max (list 0 min (list 90 angle))
  let rc 1 - 0.00032 * a - 0.000349 * a ^ 2 + 0.00000258 * a ^ 3
  let krm max (list 0 (rc * kr))
  report exp (1.86 * krm - 2.41 * krm ^ 0.934 - 0.124 * max (list 0 crr))
end

to-report logos-erosion-rweq-field-loss [ x field-length ]
  ; RWEQ's mean soil loss (kg/m^2) over a field of length L: Q(L) / L, with Q(L) = Qmax (1 -
  ; exp (-(L / s)^2)), Qmax = 109.8 x and s = 150.71 x^-0.3711, x = WF EF SCF K' COG (equations
  ; 22 to 24).
  if x <= 0 [ report 0 ]
  let l max (list 1 field-length)
  let qmax 109.8 * x
  let s 150.71 * x ^ (0 - 0.3711)
  report qmax * (1 - exp (0 - (l / s) ^ 2)) / l
end
"#;

/// Generates the complete, self-contained NetLogo 7.0.4 `.nls` file for `settings`, with the names
/// the model uses.
pub fn generate_nls(settings: &EcologySettings) -> String {
    settings.name_map().apply(&generate_legacy_nls(settings))
}

/// [`generate_nls`] with the generator's legacy names.
fn generate_legacy_nls(settings: &EcologySettings) -> String {
    let mut out = String::new();
    out.push_str(
        "; Generated by Logos from logos-ecology.toml (the ecological process library). Runs in\n\
         ; plain NetLogo 7.0.4. Do not edit by hand; change the settings and apply them again.\n\n",
    );
    let sliders = settings.legacy_sliders();
    if !sliders.is_empty() {
        out.push_str(
            "; Parameters (Interface sliders; each one's source is in `ecology.list_models`):\n",
        );
        for s in &sliders {
            out.push_str(&format!(
                ";   {} (default {}, range {} .. {})\n",
                s.name, s.default, s.min, s.max
            ));
        }
        out.push('\n');
    }

    let mut globals = vec![LEGACY_REPLICATE.to_owned()];
    globals.extend(
        settings
            .processes
            .keys()
            .map(|p| format!("logos-{p}-total")),
    );
    out.push_str(&format!(
        "; {LEGACY_REPLICATE} numbers a tournament's replicates and seeds its runs;\n\
         ; each process's total adds up its results over patches since setup.\n\
         globals [ {} ]\n\n",
        globals.join(" ")
    ));

    let uses = |m: ProcessModel| {
        settings
            .processes
            .values()
            .any(|c| c.active_models().contains(&m))
    };
    let flux = ProcessModel::all()
        .iter()
        .any(|&m| m.is_flux_law() && uses(m));
    for (used, text) in [
        (flux || uses(ProcessModel::Rweq1998), WIND_HELPERS_NLS),
        (flux, SALTATION_NLS),
        (uses(ProcessModel::Rweq1998), RWEQ_NLS),
        (uses(ProcessModel::Bagnold1941), BAGNOLD_NLS),
        (uses(ProcessModel::Owen1964), OWEN_NLS),
        (
            uses(ProcessModel::Kawamura1951) || uses(ProcessModel::White1979),
            KAWAMURA_NLS,
        ),
        (uses(ProcessModel::Chepil1962), CHEPIL_NLS),
    ] {
        if used {
            out.push_str(text);
            out.push('\n');
        }
    }

    for (p, cfg) in &settings.processes {
        out.push_str(&generate_process_section(p, cfg));
        out.push('\n');
    }
    out
}

/// `s` with its first letter in lower case, for a description inside a sentence.
fn lower_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn generate_process_section(p: &str, cfg: &ProcessConfig) -> String {
    let kind = cfg.kind;
    let q = kind.quantity();
    let models = cfg.active_models();
    let mut out = format!(
        "; --- Process {p}: {} ---\n; Reports {}, {}.\n\n",
        lower_first(kind.label()),
        q,
        kind.unit()
    );

    // The step: compute, keep, total and apply.
    out.push_str(&format!(
        "to logos-{p}  ; patch procedure: this step's {q}, kept in logos-{p}-{q}\n  \
         let amount logos-{p}-rate\n  \
         set logos-{p}-{q} amount\n  \
         set logos-{p}-total logos-{p}-total + amount\n"
    ));
    if let Some(o) = &cfg.output {
        let v = o.variable.trim();
        let sign = if kind.subtracts() { "-" } else { "+" };
        let mut value = format!("{v} {sign} amount * ({})", o.scale.trim());
        if let Some(min) = o.min {
            value = format!("max (list {min} ({value}))");
        }
        if let Some(max) = o.max {
            value = format!("min (list {max} ({value}))");
        }
        out.push_str(&format!("  set {v} {value}\n"));
    }
    out.push_str("end\n\n");

    // The chosen model.
    out.push_str(&format!(
        "to-report logos-{p}-rate  ; patch reporter: this step's {q} with the chosen model\n"
    ));
    if models.len() == 1 {
        out.push_str(&format!(
            "  report logos-{p}-rate-{}\nend\n\n",
            models[0].as_str()
        ));
    } else {
        for m in &models {
            out.push_str(&format!(
                "  if logos-{p}-model = \"{0}\" [ report logos-{p}-rate-{0} ]\n",
                m.as_str()
            ));
        }
        out.push_str(&format!(
            "  error (word \"logos-{p}-model has no model \" logos-{p}-model)\nend\n\n"
        ));
    }

    // Each model.
    for m in &models {
        out.push_str(&format!(
            "to-report logos-{p}-rate-{}  ; patch reporter: {}\n{}end\n\n",
            m.as_str(),
            m.label(),
            m.rate_body(p)
        ));
    }

    // Shared pieces of the kind.
    match kind {
        ProcessKind::WindErosion => {
            out.push_str(&format!(
                "to-report logos-{p}-bare  ; patch reporter: the share of the ground not covered\n  \
                 report 1 - max (list 0 min (list 1 logos-{p}-in-vegetation-cover))\nend\n\n"
            ));
            if models.iter().any(|m| m.is_flux_law()) {
                out.push_str(&format!(
                    "to-report logos-{p}-field-loss [ q ]\n  \
                     ; A field's mean loss (kg/m^2) when the flux q (kg/m/s) leaves its downwind edge\n  \
                     ; for the whole step, from its bare share.\n  \
                     report q * logos-{p}-in-step-days * 86400 / max (list 1 logos-{p}-in-field-length) * logos-{p}-bare\nend\n\n"
                ));
            }
        }
        ProcessKind::SoilQuality => {
            out.push_str(&format!(
                "to-report logos-{p}-janssen [ gamma gr ]\n  \
                 ; Janssen (2010), equation 4, for the step's share of a year: g_r R (R/C)^gamma (1 - R/C)\n  \
                 ; less eta x use x C / 100 (his C was 100, so eta is in percent of the capacity).\n  \
                 let r max (list 0 logos-{p}-in-resource)\n  \
                 let cap max (list 0.000001 logos-{p}-in-capacity)\n  \
                 let years logos-{p}-in-step-days / {YEAR_DAYS}\n  \
                 report years * (gr * r * (r / cap) ^ gamma * (1 - r / cap) - logos-janssen-eta * logos-{p}-in-use * cap / 100)\nend\n\n"
            ));
        }
    }

    // The inputs, as the host maps them.
    for i in cfg.used_inputs() {
        let mapped = if cfg.inputs.contains_key(&i.name) {
            "mapped by the host"
        } else {
            "placeholder: map it in logos-ecology.toml"
        };
        out.push_str(&format!(
            "to-report logos-{p}-in-{}  ; patch reporter: {} ({}), {mapped}\n  report {}\nend\n\n",
            i.name,
            lower_first(&i.description),
            i.unit,
            cfg.input_expr(&i.name)
        ));
    }

    // Observer reporters.
    out.push_str(&format!(
        "to-report logos-{p}-mean-{q}  ; observer reporter: the last step's {q}, mean over patches\n  \
         report mean [ logos-{p}-{q} ] of patches\nend\n\n\
         to-report logos-{p}-cumulative-{q}  ; observer reporter: the {q} since setup, mean over patches\n  \
         report logos-{p}-total / count patches\nend\n"
    ));
    out
}

/// Adds `__includes [ "ecology.nls" ]` and the processes' patch variables to `code`.
pub fn include_in_code(code: &str, settings: &EcologySettings) -> String {
    let out = crate::behavior::add_nls_include(code, settings.nls_file());
    let vars = settings.patch_vars();
    let refs: Vec<&str> = vars.iter().map(String::as_str).collect();
    if refs.is_empty() {
        return out;
    }
    crate::behavior::ensure_breed_and_own(&out, "patches", "patch", &refs)
}

/// Writes `ecology.toml` and `ecology.nls` into `dir` (or `logos-ecology.toml` and `logos-
/// ecology.nls` for a legacy model), updating `logos.toml` if the folder is a Logos project.
pub fn write_files(dir: &Path, settings: &EcologySettings) -> Result<Vec<AddedFile>, EcologyError> {
    let (settings_name, nls_name) = (settings.settings_file(), settings.nls_file());
    settings.save(dir)?;
    let nls_path = dir.join(nls_name);
    let nls_tmp = nls_path.with_extension("logos-tmp");
    std::fs::write(&nls_tmp, generate_nls(settings))
        .and_then(|_| std::fs::rename(&nls_tmp, &nls_path))
        .map_err(|e| EcologyError::Write(nls_path.display().to_string(), e))?;

    if dir.join(logos_project::PROJECT_FILE).is_file()
        && let Ok(mut proj) = Project::open(dir)
    {
        let mut cfg_file = FileEntry::new(settings_name, Role::Config);
        cfg_file.description = Some("Ecological process library settings".into());
        let _ = proj.set_file(&cfg_file);
        let mut nls_file = FileEntry::new(nls_name, Role::Code);
        nls_file.language = Some("netlogo".into());
        nls_file.description = Some("Generated NetLogo 7.0.4 ecological processes".into());
        let _ = proj.set_file(&nls_file);
        let _ = proj.save();
    }
    Ok(vec![
        AddedFile {
            name: settings_name.into(),
            wrote: true,
        },
        AddedFile {
            name: nls_name.into(),
            wrote: true,
        },
    ])
}

/// Wires the settings into the model: the include, the patch variables and, when `add_widgets`
/// is true, the parameters' sliders and a chooser of models for each process with more than one.
/// Returns the widgets added.
pub fn apply_to_nlogox(
    model: &mut Nlogox,
    settings: &EcologySettings,
    add_widgets: bool,
) -> Result<Vec<String>, String> {
    let before = model.code().map_err(|e| e.to_string())?;
    let after = include_in_code(&before, settings);
    if after != before {
        model.set_code(&after).map_err(|e| e.to_string())?;
    }
    let mut added = Vec::new();
    if !add_widgets {
        return Ok(added);
    }
    let existing = model.typed_widgets();
    let mut vars: Vec<String> = existing
        .iter()
        .filter_map(|w| w.data.variable().map(str::to_ascii_lowercase))
        .collect();
    // New widgets go in a column of their own to the right of the existing ones.
    let base_x = existing
        .iter()
        .map(|w| w.x + w.width + 12)
        .max()
        .unwrap_or(10);
    let mut next_y = 10;

    for (p, cfg) in &settings.processes {
        if !cfg.is_multi_model() {
            continue;
        }
        let var = settings.chooser(p);
        let choices: Vec<String> = cfg
            .active_models()
            .iter()
            .map(|m| m.as_str().to_owned())
            .collect();
        let idx = match existing.iter().position(|w| {
            w.data
                .variable()
                .is_some_and(|v| v.eq_ignore_ascii_case(&var))
        }) {
            Some(i) => i,
            None => {
                let xml = logos_nlogox::widgets::new_widget_xml("chooser", base_x, next_y, &var)
                    .ok_or_else(|| "cannot create chooser xml".to_owned())?;
                let i = model.add_widget(&xml).map_err(|e| e.to_string())?;
                next_y += 60;
                vars.push(var.to_ascii_lowercase());
                added.push(var.clone());
                i
            }
        };
        crate::behavior::set_chooser_choices(model, idx, &choices, 0).map_err(|e| e.to_string())?;
    }

    for spec in settings.required_sliders() {
        if vars.contains(&spec.name.to_ascii_lowercase()) {
            continue;
        }
        let xml = logos_nlogox::widgets::new_widget_xml("slider", base_x, next_y, &spec.name)
            .ok_or_else(|| "cannot create slider xml".to_owned())?;
        let idx = model.add_widget(&xml).map_err(|e| e.to_string())?;
        for (attr, value) in [
            ("min", spec.min),
            ("max", spec.max),
            ("default", spec.default),
            ("step", spec.step),
        ] {
            model
                .set_widget_attribute(idx, attr, &value.to_string())
                .map_err(|e| e.to_string())?;
        }
        next_y += 55;
        vars.push(spec.name.to_ascii_lowercase());
        added.push(spec.name);
    }
    Ok(added)
}

/// Which procedures of the model's code call each process's step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EcologyWiring {
    /// Process name to the procedures that call `<process>-step`.
    pub called_in: BTreeMap<String, Vec<String>>,
}

pub fn wiring(code: &str, settings: &EcologySettings) -> EcologyWiring {
    let mut called_in: BTreeMap<String, Vec<String>> = settings
        .processes
        .keys()
        .map(|p| (p.clone(), Vec::new()))
        .collect();
    let map = settings.name_map();
    for proc in logos_syntax::parse(code).source_file().procedures() {
        let Some(name_tok) = proc.name() else {
            continue;
        };
        let name = name_tok.text().to_ascii_lowercase();
        let body = &code[proc.span()];
        let words: Vec<String> = body
            .lines()
            .map(|l| l.split(';').next().unwrap_or(""))
            .flat_map(|l| l.split(|c: char| c.is_whitespace() || "[]()\"".contains(c)))
            .filter(|t| !t.is_empty())
            .map(str::to_ascii_lowercase)
            .skip(2)
            .collect();
        for (p, procs) in called_in.iter_mut() {
            if words.contains(&map.name(&format!("logos-{p}")).to_ascii_lowercase()) {
                procs.push(name.clone());
            }
        }
    }
    EcologyWiring { called_in }
}

// ============================================================================
// Capabilities (`ecology.list_models`, `ecology.read`, `ecology.apply`, `ecology.tournament`)
// ============================================================================

pub(crate) fn entries() -> Vec<Entry> {
    vec![
        entry::<EcologyListModels>(),
        entry::<EcologyRead>(),
        entry::<EcologyApply>(),
        entry::<EcologyTournament>(),
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ModelDescriptor {
    pub id: ProcessModel,
    pub kind: ProcessKind,
    pub label: String,
    pub reference: String,
    pub description: String,
    pub assumptions: Vec<String>,
    /// The inputs it reads (see the kind's inputs for units).
    pub inputs: Vec<String>,
    pub parameters: Vec<ParameterSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct KindDescriptor {
    pub kind: ProcessKind,
    pub label: String,
    pub description: String,
    /// What its models report each step (`loss` or `change`) and in what units.
    pub quantity: String,
    pub unit: String,
    pub inputs: Vec<InputSpec>,
    pub models: Vec<ModelDescriptor>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EcologyCatalog {
    pub kinds: Vec<KindDescriptor>,
}

pub fn catalog() -> EcologyCatalog {
    let kinds = ProcessKind::all()
        .iter()
        .map(|&k| KindDescriptor {
            kind: k,
            label: k.label().into(),
            description: k.description().into(),
            quantity: k.quantity().into(),
            unit: k.unit().into(),
            inputs: k.inputs(),
            models: ProcessModel::all()
                .iter()
                .filter(|m| m.kind() == k)
                .map(|&m| ModelDescriptor {
                    id: m,
                    kind: k,
                    label: m.label().into(),
                    reference: m.reference().into(),
                    description: m.description().into(),
                    assumptions: m.assumptions().into_iter().map(String::from).collect(),
                    inputs: m.inputs().iter().map(|s| s.to_string()).collect(),
                    parameters: m
                        .parameters()
                        .into_iter()
                        .map(|mut p| {
                            p.slider.name = new_name(&p.slider.name, &[]);
                            p
                        })
                        .collect(),
                })
                .collect(),
        })
        .collect();
    EcologyCatalog { kinds }
}

pub struct EcologyListModels;

impl Capability for EcologyListModels {
    const NAME: &'static str = "ecology.list_models";
    const DESCRIPTION: &'static str = "List the ecological process library's process kinds and their models: wind erosion (the WEQ's first steps with Chepil's monthly climatic factor, RWEQ, and four saltation flux laws) and soil quality (Janssen 2010), with each model's reference, inputs, parameters and assumptions.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = crate::behavior::EmptyParams;
    type Output = EcologyCatalog;

    fn call(_cx: &Context, _params: Self::Params) -> Result<Self::Output, CallError> {
        Ok(catalog())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EcologyState {
    pub present: bool,
    pub included: bool,
    pub settings: EcologySettings,
    pub wiring: EcologyWiring,
    pub required_sliders: Vec<SliderSpec>,
    pub observer_reporters: Vec<String>,
    /// Process name to the inputs left on their placeholders.
    pub unmapped_inputs: BTreeMap<String, Vec<String>>,
}

pub fn read_state(model_path: &Path, model_text: &str) -> Result<EcologyState, CallError> {
    let dir = model_path.parent().unwrap_or(Path::new("."));
    let n = Nlogox::parse(model_text).map_err(|e| CallError::failed(e.to_string()))?;
    let code = n.code().map_err(|e| CallError::failed(e.to_string()))?;
    let loaded =
        EcologySettings::load_for(dir, &code).map_err(|e| CallError::failed(e.to_string()))?;
    let present = loaded.is_some();
    let mut settings = loaded.unwrap_or_default();
    settings.legacy = uses_legacy_names(&code);
    Ok(EcologyState {
        present,
        included: code.contains(&format!("\"{}\"", settings.nls_file())),
        wiring: wiring(&code, &settings),
        required_sliders: settings.required_sliders(),
        observer_reporters: settings.observer_reporters(),
        unmapped_inputs: settings
            .processes
            .iter()
            .map(|(p, c)| (p.clone(), c.unmapped_inputs()))
            .collect(),
        settings,
    })
}

pub struct EcologyRead;

impl Capability for EcologyRead {
    const NAME: &'static str = "ecology.read";
    const DESCRIPTION: &'static str = "Read the project's ecological process settings (ecology.toml), where the model calls each process, and the inputs left unmapped.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = crate::behavior::ModelParam;
    type Output = EcologyState;

    fn call(cx: &Context, params: Self::Params) -> Result<Self::Output, CallError> {
        let (path, n) = crate::behavior::load_model(cx, params.model.as_deref())?;
        read_state(&path, n.text())
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct EcologyApplyParams {
    pub model: Option<String>,
    /// The process to add or replace (a NetLogo name such as `wind-erosion`).
    pub process: Option<String>,
    /// Its configuration.
    pub config: Option<ProcessConfig>,
    /// The whole settings, replacing the file's.
    pub settings: Option<EcologySettings>,
    /// Whether to add the parameters' sliders and the model choosers that are missing.
    pub add_widgets: bool,
}

impl Default for EcologyApplyParams {
    fn default() -> Self {
        Self {
            model: None,
            process: None,
            config: None,
            settings: None,
            add_widgets: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EcologyApplyOutput {
    pub files: Vec<AddedFile>,
    pub added_widgets: Vec<String>,
    pub observer_reporters: Vec<String>,
    pub state: EcologyState,
    pub change: Change,
    pub summary: String,
}

fn invalid(msg: impl Into<String>) -> CallError {
    CallError::new(ErrorKind::InvalidParams, msg.into())
}

/// For a legacy model (one that includes `logos-ecology.nls`), the settings it gets when it
/// is renamed and the map of its legacy names to the current ones, checked against the model's own
/// names; `None` for a model with the current names or without the library. The rename itself is
/// [`crate::behavior::plan_rename`]'s, for both libraries at once.
pub fn legacy_rename(
    dir: &Path,
    model: &Nlogox,
) -> Result<Option<(EcologySettings, NameMap)>, String> {
    let code = model.code().map_err(|e| e.to_string())?;
    if !uses_legacy_names(&code) {
        return Ok(None);
    }
    let mut new = EcologySettings::load_file(dir, true)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("There is no {LEGACY_SETTINGS_FILE} beside the model."))?;
    new.legacy = false;
    new.names.clear();
    for cfg in new.processes.values_mut() {
        cfg.parameters = std::mem::take(&mut cfg.parameters)
            .into_iter()
            .map(|(k, v)| (new_name(&k, &[]), v))
            .collect();
    }
    new.resolve_names(model)?;
    let map = new.name_map();
    Ok(Some((new, map)))
}

/// Readies `settings` for `model`: the legacy or current names (as its include
/// says), the saved overrides, and the current names checked against the model's own.
pub fn prepare(settings: &mut EcologySettings, dir: &Path, model: &Nlogox) -> Result<(), String> {
    let code = model.code().map_err(|e| e.to_string())?;
    settings.legacy = uses_legacy_names(&code);
    if let Ok(Some(saved)) = EcologySettings::load_for(dir, &code) {
        for (k, v) in saved.names {
            settings.names.entry(k).or_insert(v);
        }
    }
    settings.resolve_names(model)
}

fn resolve_apply_settings(
    dir: &Path,
    model: &Nlogox,
    params: &EcologyApplyParams,
) -> Result<EcologySettings, CallError> {
    let code = model.code().map_err(|e| CallError::failed(e.to_string()))?;
    let mut settings = match &params.settings {
        Some(s) => s.clone(),
        None => EcologySettings::load_for(dir, &code)
            .map_err(|e| CallError::failed(e.to_string()))?
            .unwrap_or_default(),
    };
    let config = params.config.clone();
    match (&params.process, config) {
        (Some(p), cfg) => {
            let p = p.trim();
            if p.is_empty() {
                return Err(invalid("process name must not be empty"));
            }
            let cfg = cfg.unwrap_or_default();
            settings.processes.insert(p.to_owned(), cfg);
        }
        (None, Some(cfg)) => {
            let name = cfg.kind.as_str().to_owned();
            settings.processes.insert(name, cfg);
        }
        (None, None) if settings.processes.is_empty() => {
            settings
                .processes
                .insert("wind-erosion".into(), ProcessConfig::default());
        }
        (None, None) => {}
    }
    settings.validate().map_err(invalid)?;
    prepare(&mut settings, dir, model).map_err(invalid)?;
    Ok(settings)
}

pub struct EcologyApply;

impl Capability for EcologyApply {
    const NAME: &'static str = "ecology.apply";
    const DESCRIPTION: &'static str = "Apply ecological process settings: write ecology.toml and ecology.nls, and add the include, patch variables, parameter sliders and model choosers to <model>.nlogox.";
    const CATEGORIES: &'static [Category] = &[Category::Edit];
    type Params = EcologyApplyParams;
    type Output = EcologyApplyOutput;

    fn summary(params: &Self::Params) -> String {
        match (&params.process, &params.config) {
            (Some(p), Some(c)) => format!("Apply {} to {p}", c.model.as_str()),
            (None, Some(c)) => format!("Apply {} to {}", c.model.as_str(), c.kind.as_str()),
            (Some(p), None) => format!("Apply ecological process {p}"),
            (None, None) => "Apply ecological process settings".into(),
        }
    }

    fn preview(cx: &Context, params: &Self::Params) -> Result<Preview, CallError> {
        let (path, mut n) = crate::behavior::load_model(cx, params.model.as_deref())?;
        let dir = path.parent().unwrap_or(Path::new("."));
        let settings = resolve_apply_settings(dir, &n, params)?;
        let before = n.text().to_owned();
        apply_to_nlogox(&mut n, &settings, params.add_widgets).map_err(CallError::failed)?;
        let summary = Self::summary(params);
        let change = Change::between(&path, summary.clone(), &before, n.text());
        Ok(Preview {
            summary,
            change: Some(change),
        })
    }

    fn call(cx: &Context, params: Self::Params) -> Result<Self::Output, CallError> {
        let (path, current) = crate::behavior::load_model(cx, params.model.as_deref())?;
        let dir = path
            .parent()
            .ok_or_else(|| CallError::failed("model path has no parent folder"))?;
        let settings = resolve_apply_settings(dir, &current, &params)?;
        let summary = Self::summary(&params);
        let mut added_widgets = Vec::new();
        let actor = cx.session.actor.label();
        let (before, after) = cx.host.edit_model(&path, &actor, &mut |n| {
            added_widgets =
                apply_to_nlogox(n, &settings, params.add_widgets).map_err(CallError::failed)?;
            Ok(summary.clone())
        })?;
        let change = Change::between(&path, summary.clone(), &before, &after);
        let files = write_files(dir, &settings).map_err(|e| CallError::failed(e.to_string()))?;
        let state = read_state(&path, &after)?;
        Ok(EcologyApplyOutput {
            files,
            added_widgets,
            observer_reporters: state.observer_reporters.clone(),
            state,
            change,
            summary,
        })
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct EcologyTournamentParams {
    pub model: Option<String>,
    /// The process whose models are compared; it is created if the settings lack it.
    pub process: String,
    /// The models to compare, all of the process's kind.
    pub models: Vec<ProcessModel>,
    pub experiment_name: Option<String>,
    pub repetitions: u32,
    pub time_limit: u64,
    /// The metric the comparison plots; `<process>-cumulative-<quantity>` by default.
    pub primary_metric: Option<String>,
}

impl Default for EcologyTournamentParams {
    fn default() -> Self {
        Self {
            model: None,
            process: "wind-erosion".into(),
            models: vec![
                ProcessModel::Bagnold1941,
                ProcessModel::Owen1964,
                ProcessModel::White1979,
            ],
            experiment_name: None,
            repetitions: 10,
            time_limit: 100,
            primary_metric: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EcologyTournamentOutput {
    pub experiment: String,
    pub variable: String,
    pub swept_models: Vec<String>,
    pub metrics: Vec<String>,
    pub analyses: Vec<Json>,
    pub change: Change,
    pub summary: String,
}

fn tournament_names(
    params: &EcologyTournamentParams,
    settings: &EcologySettings,
) -> (String, String, Vec<String>) {
    let p = params.process.trim();
    let exp = params
        .experiment_name
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("{p}-model-tournament"));
    let swept = params
        .models
        .iter()
        .map(|m| m.as_str().to_owned())
        .collect();
    (exp, settings.chooser(p), swept)
}

/// What [`configure_tournament`] made: the experiment, its model variable, the swept models,
/// the metrics and the analyses.
pub type Tournament = (String, String, Vec<String>, Vec<String>, Vec<Json>);

/// Compiles the models into the process, wires the model, and creates or updates the
/// BehaviorSpace experiment that runs each model once per replicate from matched seeds.
pub fn configure_tournament(
    model_path: &Path,
    n: &mut Nlogox,
    params: &EcologyTournamentParams,
) -> Result<Tournament, CallError> {
    let p = params.process.trim();
    if p.is_empty() {
        return Err(invalid("process name must not be empty"));
    }
    let mut models: Vec<ProcessModel> = Vec::new();
    for &m in &params.models {
        if !models.contains(&m) {
            models.push(m);
        }
    }
    if models.len() < 2 {
        return Err(invalid("a model tournament needs at least 2 models"));
    }
    let dir = model_path.parent().unwrap_or(Path::new("."));
    let code = n.code().map_err(|e| CallError::failed(e.to_string()))?;
    let mut settings = EcologySettings::load_for(dir, &code)
        .map_err(|e| CallError::failed(e.to_string()))?
        .unwrap_or_default();
    let cfg = settings
        .processes
        .entry(p.to_owned())
        .or_insert_with(|| ProcessConfig::starter(models[0]));
    cfg.model = models[0];
    cfg.models = models.clone();
    settings.validate().map_err(invalid)?;
    prepare(&mut settings, dir, n).map_err(invalid)?;

    apply_to_nlogox(n, &settings, true).map_err(CallError::failed)?;
    write_files(dir, &settings).map_err(|e| CallError::failed(e.to_string()))?;

    let (exp, var, swept) = tournament_names(params, &settings);
    let q = settings.processes[p].kind.quantity();
    let map = settings.name_map();
    let replicate = settings.replicate_variable();
    let reporters = vec![
        map.name(&format!("logos-{p}-cumulative-{q}")),
        map.name(&format!("logos-{p}-mean-{q}")),
    ];
    let primary = params
        .primary_metric
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| reporters[0].clone());
    let metrics = crate::behavior::ensure_tournament_experiment_xml(
        n,
        &exp,
        params.repetitions.max(1),
        params.time_limit.max(1),
        &var,
        &swept,
        Some(&primary),
        &reporters,
        &replicate,
    )
    .map_err(CallError::failed)?;

    let discipline = |kind: &str| {
        crate::notebook::analysis_catalog()
            .templates
            .into_iter()
            .find(|t| t.kind == kind)
            .map(|t| t.discipline)
            .unwrap_or_default()
    };
    let mut analyses = vec![
        json!({
            "discipline": discipline("paradigm_tournament_comparison"),
            "kind": "paradigm_tournament_comparison",
            "bindings": { "paradigm_param": var, "target_metric": primary },
            "metrics": metrics,
            "reason": format!("Compares {primary} across the {p} models from matched seeds."),
        }),
        json!({
            "discipline": discipline("line_over_ticks"),
            "kind": "line_over_ticks",
            // One line for each model.
            "bindings": { "group_param": var },
            "metrics": reporters,
            "reason": format!("The {p} models' {q} over time."),
        }),
    ];
    analyses.extend(crate::notebook::replicates_suggestion(1, Some(&replicate)));
    let items: Vec<crate::notebook::AnalysisItem> = analyses
        .iter()
        .filter_map(|a| serde_json::from_value(a.clone()).ok())
        .collect();
    crate::behavior::add_experiment_analyses(model_path, &exp, &items)
        .map_err(CallError::failed)?;
    Ok((exp, var, swept, metrics, analyses))
}

pub struct EcologyTournament;

impl Capability for EcologyTournament {
    const NAME: &'static str = "ecology.tournament";
    const DESCRIPTION: &'static str = "Configure a BehaviorSpace experiment that runs each of a process's models (<process>-model) once per replicate from matched seeds, to compare them.";
    const CATEGORIES: &'static [Category] = &[Category::Edit];
    type Params = EcologyTournamentParams;
    type Output = EcologyTournamentOutput;

    fn summary(params: &Self::Params) -> String {
        let names: Vec<&str> = params.models.iter().map(|m| m.as_str()).collect();
        format!(
            "Configure model tournament for {} ({})",
            params.process.trim(),
            names.join(", ")
        )
    }

    fn preview(cx: &Context, params: &Self::Params) -> Result<Preview, CallError> {
        let (path, mut n) = crate::behavior::load_model(cx, params.model.as_deref())?;
        let before = n.text().to_owned();
        let dir = path.parent().unwrap_or(Path::new("."));
        let code = n.code().unwrap_or_default();
        let mut settings = EcologySettings::load_for(dir, &code)
            .ok()
            .flatten()
            .unwrap_or_default();
        settings.legacy = uses_legacy_names(&code);
        let (exp, var, swept) = tournament_names(params, &settings);
        crate::behavior::ensure_tournament_experiment_xml(
            &mut n,
            &exp,
            params.repetitions.max(1),
            params.time_limit.max(1),
            &var,
            &swept,
            params.primary_metric.as_deref(),
            &[],
            &settings.replicate_variable(),
        )
        .map_err(CallError::failed)?;
        let summary = Self::summary(params);
        let change = Change::between(&path, summary.clone(), &before, n.text());
        Ok(Preview {
            summary,
            change: Some(change),
        })
    }

    fn call(cx: &Context, params: Self::Params) -> Result<Self::Output, CallError> {
        let path: PathBuf = cx.model(params.model.as_deref())?;
        let summary = Self::summary(&params);
        let actor = cx.session.actor.label();
        let mut made = None;
        let (before, after) = cx.host.edit_model(&path, &actor, &mut |n| {
            made = Some(configure_tournament(&path, n, &params)?);
            Ok(summary.clone())
        })?;
        let (experiment, variable, swept_models, metrics, analyses) =
            made.ok_or_else(|| CallError::failed("tournament configuration did not complete"))?;
        let change = Change::between(&path, summary.clone(), &before, &after);
        Ok(EcologyTournamentOutput {
            experiment,
            variable,
            swept_models,
            metrics,
            analyses,
            change,
            summary,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_models_settings() -> EcologySettings {
        let mut s = EcologySettings::default();
        for &k in ProcessKind::all() {
            let models: Vec<ProcessModel> = ProcessModel::all()
                .iter()
                .copied()
                .filter(|m| m.kind() == k)
                .collect();
            let mut cfg = ProcessConfig::starter(models[0]);
            cfg.models = models;
            s.processes.insert(k.as_str().into(), cfg);
        }
        s
    }

    #[test]
    fn settings_round_trip_through_toml() {
        let mut s = all_models_settings();
        let cfg = s.processes.get_mut("wind-erosion").unwrap();
        cfg.inputs.insert("wind-speed".into(), "wind * 5.6".into());
        cfg.output = Some(OutputMapping {
            variable: "topsoil".into(),
            scale: "1 / 390".into(),
            min: Some(0.0),
            max: None,
        });
        cfg.parameters.insert("logos-wind-weibull-k".into(), 2.2);
        let text = s.to_toml();
        assert_eq!(EcologySettings::parse(&text).unwrap(), s, "{text}");
        assert!(text.contains("[processes.wind-erosion.inputs]"), "{text}");
    }

    #[test]
    fn generated_code_parses_for_each_model_and_all_together() {
        let mut cases: Vec<EcologySettings> = ProcessModel::all()
            .iter()
            .map(|&m| EcologySettings::starter(m.kind().as_str(), m))
            .collect();
        cases.push(all_models_settings());
        for s in cases {
            let nls = generate_nls(&s);
            let parsed = logos_syntax::parse(&nls);
            assert!(parsed.errors.is_empty(), "{:?}\n{nls}", parsed.errors);
            for (p, cfg) in &s.processes {
                assert!(nls.contains(&format!("to {p}-step  ;")), "{nls}");
                for m in cfg.active_models() {
                    assert!(
                        nls.contains(&format!("to-report {p}-rate-{}", m.as_str())),
                        "{nls}"
                    );
                }
                // No library name contains `logos-`.
                assert!(!nls.to_ascii_lowercase().contains("logos-"), "{nls}");
            }
            for r in s.observer_reporters() {
                assert!(nls.contains(&format!("to-report {r}")), "{r}\n{nls}");
            }
        }
    }

    #[test]
    fn output_mapping_subtracts_a_loss_and_adds_a_change() {
        let mut s = EcologySettings::starter("wind-erosion", ProcessModel::Owen1964);
        s.processes.get_mut("wind-erosion").unwrap().output = Some(OutputMapping {
            variable: "topsoil".into(),
            scale: "1 / 390".into(),
            min: Some(0.0),
            max: None,
        });
        let mut soil = ProcessConfig::starter(ProcessModel::Janssen2010Hysteresis);
        soil.output = Some(OutputMapping {
            variable: "topsoil".into(),
            scale: "1".into(),
            min: Some(0.0),
            max: Some(1.0),
        });
        s.processes.insert("soil-quality".into(), soil);
        let nls = generate_nls(&s);
        assert!(
            nls.contains("set topsoil max (list 0 (topsoil - amount * (1 / 390)))"),
            "{nls}"
        );
        assert!(
            nls.contains("set topsoil min (list 1 (max (list 0 (topsoil + amount * (1)))))"),
            "{nls}"
        );
    }

    #[test]
    fn validation_refuses_unknown_inputs_and_mixed_kinds() {
        let mut s = EcologySettings::starter("wind-erosion", ProcessModel::Owen1964);
        s.processes
            .get_mut("wind-erosion")
            .unwrap()
            .inputs
            .insert("wind".into(), "5".into());
        assert!(s.validate().unwrap_err().contains("no input wind"));
        let mut s = EcologySettings::starter("wind-erosion", ProcessModel::Owen1964);
        s.processes.get_mut("wind-erosion").unwrap().models =
            vec![ProcessModel::Janssen2010Reversible];
        assert!(s.validate().unwrap_err().contains("soil-quality"));
        let s = EcologySettings::starter("Wind Erosion", ProcessModel::Owen1964);
        assert!(s.validate().is_err());
    }

    #[test]
    fn includes_and_patch_variables_go_into_the_code_once() {
        let code = "__includes [ \"behavior.nls\" ]\npatches-own [\n  topsoil ; 0 to 1 [worn]\n]\nto setup\nend\n";
        let s = all_models_settings();
        let out = include_in_code(code, &s);
        assert!(
            out.starts_with("__includes [ \"behavior.nls\" \"ecology.nls\" ]"),
            "{out}"
        );
        assert!(out.contains("wind-erosion-loss"), "{out}");
        assert!(out.contains("soil-quality-change"), "{out}");
        assert!(out.contains("; 0 to 1 [worn]"), "{out}");
        assert_eq!(include_in_code(&out, &s), out);
    }

    #[test]
    fn every_model_has_a_reference_assumptions_and_sourced_parameters() {
        let cat = catalog();
        assert_eq!(cat.kinds.len(), 2);
        for k in &cat.kinds {
            let names: Vec<&str> = k.inputs.iter().map(|i| i.name.as_str()).collect();
            for m in &k.models {
                assert!(
                    !m.reference.is_empty() && !m.assumptions.is_empty(),
                    "{:?}",
                    m.id
                );
                for i in &m.inputs {
                    assert!(names.contains(&i.as_str()), "{:?} reads unknown {i}", m.id);
                }
                for p in &m.parameters {
                    let s = &p.slider;
                    assert!(!p.source.is_empty(), "{}", s.name);
                    assert!(s.min <= s.default && s.default <= s.max, "{}", s.name);
                }
            }
        }
    }
}
