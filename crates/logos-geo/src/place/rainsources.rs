//! Where rain records come from: every precipitation source Logos knows about for any place,
//! with where it covers, which years, how fine, under what license and access, and whether this
//! crate can fetch it yet. The pattern is the wind registry's (`wind/sources.rs`).
//!
//! The data panel asks [`for_place`] with the place's area and the years the model needs (its
//! era; for a modern model with no era, [`default_span`] gives 1991 to 2020) and gets back every
//! source, each marked: usable for the whole span, usable for part of it (with the years),
//! outside the place's coverage, or outside the era; and its access state: ready, needs your
//! account, or coming soon. Nothing is ever shown as done that was not written.
//!
//! Nothing here touches the network. Years before the common era are negative (1500 BCE is
//! -1500); there is no year 0 in the registry's words.
//!
//! What is recorded is what the providers' pages said (marked in each `notes`) and what the wind
//! registry records. Where a license or a figure was not confirmed it says
//! "to verify"; where no citation is recorded it says "no citation recorded". Nothing here is
//! invented to fill a gap.

use serde::Serialize;

use crate::Envelope;

/// What kind of record it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// A grid made from stations and/or satellites for the real years.
    Gridded,
    /// Weather stations: points, not an area.
    Station,
    /// A weather model fitted to observations.
    Reanalysis,
    /// A model of past climates in steps of decades to centuries.
    PaleoClimatology,
    /// Averages for a reference period, not a year-by-year series.
    Climatology,
}

/// The step of the series.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Step {
    Hourly,
    Daily,
    Monthly,
    Annual,
    /// One value for a reference period (WorldClim).
    Normals,
    /// One value per hundred years.
    Century,
}

/// What the user must have to get it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Access {
    Open,
    AccountAndToken,
    Registration,
}

/// Where on Earth a source covers. Degrees, west and south negative.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Coverage {
    /// Anywhere (a land product still has no values at sea).
    Global,
    /// All longitudes between two latitudes.
    Lat { north: f64, south: f64 },
    /// A box.
    Box {
        west: f64,
        east: f64,
        south: f64,
        north: f64,
    },
}

const EPS: f64 = 1e-9;

impl Coverage {
    /// Whether the whole area is inside the coverage.
    pub fn contains(&self, a: Envelope) -> bool {
        let lon_ok = a.min_x >= -180.0 - EPS && a.max_x <= 180.0 + EPS;
        let lat_ok = a.min_y >= -90.0 - EPS && a.max_y <= 90.0 + EPS;
        match *self {
            Coverage::Global => lon_ok && lat_ok,
            Coverage::Lat { north, south } => {
                lon_ok && a.max_y <= north + EPS && a.min_y >= south - EPS
            }
            Coverage::Box {
                west,
                east,
                south,
                north,
            } => {
                a.min_x >= west - EPS
                    && a.max_x <= east + EPS
                    && a.min_y >= south - EPS
                    && a.max_y <= north + EPS
            }
        }
    }

    /// Plain words for where it covers.
    pub fn words(&self) -> String {
        match *self {
            Coverage::Global => "worldwide".to_string(),
            Coverage::Lat { north, south } => {
                format!("{} to {}", lat_words(north), lat_words(south))
            }
            Coverage::Box {
                west,
                east,
                south,
                north,
            } => format!(
                "{} to {}, {} to {}",
                lat_words(south),
                lat_words(north),
                lon_words(west),
                lon_words(east)
            ),
        }
    }
}

fn lat_words(v: f64) -> String {
    if v >= 0.0 {
        format!("{} N", trim(v))
    } else {
        format!("{} S", trim(-v))
    }
}

fn lon_words(v: f64) -> String {
    if v >= 0.0 {
        format!("{} E", trim(v))
    } else {
        format!("{} W", trim(-v))
    }
}

fn trim(v: f64) -> String {
    let s = format!("{v:.1}");
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

/// A year as the user reads it: 1850, or 1500 BCE for -1500.
pub fn year_words(y: i32) -> String {
    if y < 0 {
        format!("{} BCE", -y)
    } else {
        y.to_string()
    }
}

/// How much a fetch costs, as a model of the years asked for. Always an estimate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum SizeModel {
    /// Read in part: bytes per year, low and high.
    PerYear { low: u64, high: u64 },
    /// Whole files that each hold `chunk_years` years.
    WholeChunks { chunk_years: i32, chunk_bytes: u64 },
    /// One whole file for the whole record.
    WholeFile { bytes: u64 },
    /// Not known until the server answers.
    Unknown,
}

impl SizeModel {
    /// Bytes to download for `years` (inclusive), low and high; `None` when unknown.
    pub fn estimate(&self, years: (i32, i32)) -> Option<(u64, u64)> {
        let n = (i64::from(years.1) - i64::from(years.0) + 1).max(0) as u64;
        match *self {
            SizeModel::PerYear { low, high } => Some((low * n, high * n)),
            SizeModel::WholeChunks {
                chunk_years,
                chunk_bytes,
            } => {
                let chunks = n.div_ceil(chunk_years.max(1) as u64);
                // A span that straddles a chunk edge needs one more.
                Some((chunks * chunk_bytes, (chunks + 1) * chunk_bytes))
            }
            SizeModel::WholeFile { bytes } => Some((bytes, bytes)),
            SizeModel::Unknown => None,
        }
    }
}

/// What the user is told about one source.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceInfo {
    /// The id the page and `want.rain.source` use.
    pub id: &'static str,
    pub name: &'static str,
    pub by: &'static str,
    pub kind: Kind,
    pub coverage: Coverage,
    /// First and last year it holds. Years before the common era are negative. `None` for the
    /// last year means "to the present".
    pub first_year: i32,
    pub last_year: Option<i32>,
    /// True when the first or last year is not confirmed.
    pub years_to_verify: bool,
    pub step: Step,
    pub resolution: &'static str,
    /// The grid cell in degrees, for a source on a regular grid; `None` for weather stations (points).
    pub cell_degrees: Option<f64>,
    pub units: &'static str,
    /// The license as the source states it.
    pub license: &'static str,
    pub license_url: &'static str,
    /// True where the license is not settled.
    pub license_to_verify: bool,
    /// The citation the source asks for, or "no citation recorded".
    pub citation: &'static str,
    pub access: Access,
    /// One line about the account, token or registration (empty when open).
    pub access_note: &'static str,
    pub host: &'static str,
    pub size: SizeModel,
    /// Whether this crate can fetch and write it now.
    pub built: bool,
    /// Anything else the user should know, plainly, including what was and was not checked.
    pub notes: &'static str,
}

pub const NO_CITATION: &str = "no citation recorded";

pub const CHIRPS3: SourceInfo = SourceInfo {
    id: "chirps3",
    name: "CHIRPS v3.0",
    by: "Climate Hazards Center, UC Santa Barbara",
    kind: Kind::Gridded,
    coverage: Coverage::Lat {
        north: 60.0,
        south: -60.0,
    },
    first_year: 1981,
    last_year: None,
    years_to_verify: false,
    step: Step::Monthly,
    resolution: "0.05 degrees (about 5 km)",
    cell_degrees: Some(0.05),
    units: "mm per month",
    license: "Public domain (the Climate Hazards Center waived its rights) and Creative Commons \
Attribution 4.0 International: credit the data",
    license_url: "https://www.chc.ucsb.edu/data/chirps3",
    license_to_verify: false,
    citation: "Climate Hazards Center Infrared Precipitation with Stations version 3 (CHIRPS3) \
Data Repository: https://doi.org/10.15780/G2JQ0P (2025).",
    access: Access::Open,
    access_note: "",
    host: "data.chc.ucsb.edu (no account)",
    size: SizeModel::PerYear {
        low: 330_000,
        high: 440_000,
    },
    built: true,
    notes: "Satellite and station blend, land only. Read in part, so the size is an estimate. \
At 5 km a small place is one to four cells.",
};

pub const CHIRPS2: SourceInfo = SourceInfo {
    id: "chirps2",
    name: "CHIRPS v2.0",
    by: "Climate Hazards Center, UC Santa Barbara",
    kind: Kind::Gridded,
    coverage: Coverage::Lat {
        north: 50.0,
        south: -50.0,
    },
    first_year: 1981,
    last_year: Some(2026),
    years_to_verify: false,
    step: Step::Monthly,
    resolution: "0.05 degrees (about 5 km)",
    cell_degrees: Some(0.05),
    units: "mm per month",
    license: "Public domain (rights waived); the provider's README asks for the citation",
    license_url: "https://www.chc.ucsb.edu/data/chirps",
    license_to_verify: false,
    citation: "Funk, C.C., Peterson, P.J., Landsfeld, M.F., Pedreros, D.H., Verdin, J.P., \
Rowland, J.D., Romero, B.E., Husak, G.J., Michaelsen, J.C., and Verdin, A.P., 2014, A \
quasi-global precipitation time series for drought monitoring: U.S. Geological Survey Data \
Series 832, 4 p.",
    access: Access::Open,
    access_note: "",
    host: "data.chc.ucsb.edu (no account)",
    size: SizeModel::PerYear {
        low: 173_690_952,
        high: 173_690_952,
    },
    built: true,
    notes: "Production ends after December 2026. Monthly files can only be downloaded whole \
(14.5 MB a month, 174 MB a year): heavy. v3 is the current version; v2 and v3 are never \
mixed in one series.",
};

pub const GPCC: SourceInfo = SourceInfo {
    id: "gpcc",
    name: "GPCC Precipitation Analysis Monthly, version 2025",
    by: "Global Precipitation Climatology Centre, Deutscher Wetterdienst",
    kind: Kind::Gridded,
    coverage: Coverage::Global,
    first_year: 1891,
    last_year: None,
    years_to_verify: false,
    step: Step::Monthly,
    resolution: "1.0 degree (about 100 km); the provider also offers 0.5 and 0.25 degrees",
    cell_degrees: Some(1.0),
    units: "mm per month",
    license: "DWD's legal notice (the Terms of Use linked from the GPCC page, read 2026-11-24) says the DWD's open spatial data may be re-used under CC BY 4.0 if the source is acknowledged. The GPCC page itself states no license, only to quote the citation; that this dataset falls under that wording is to verify",
    license_url: "https://www.dwd.de/EN/service/legal_notice/legal_notice.html",
    license_to_verify: true,
    citation: "Ziese, Markus (2025): GPCC Precipitation Analysis Monthly Version 2025 at DOI: 10.5676/DWD_GPCC/MONTHLY_V2025_100 (the provider lists _050 for 0.5 degrees and _025 for 0.25 degrees). Global Precipitation Climatology Centre (GPCC, http://gpcc.dwd.de/) at Deutscher Wetterdienst.",
    access: Access::Open,
    access_note: "",
    host: "opendata.dwd.de (no account)",
    size: SizeModel::WholeChunks {
        chunk_years: 5,
        chunk_bytes: 15_243_490,
    },
    built: true,
    notes: "Rain-gauge analysis, land only, the only built source before 1981. Whole files of \
five years (1891 to 2020, then 2021 to 2024, then one file a month): about 15 MB per file at 1.0 \
degree, measured on the 1951 to 1955 file. At 1.0 degree a small place is ONE cell about 100 km \
wide; that is a regional rain, not the place's own. Stations are few before about 1900, so the \
early years are less certain.",
};

pub const GHCN_DAILY: SourceInfo = SourceInfo {
    id: "ghcn-daily",
    name: "NOAA GHCN-Daily",
    by: "NOAA National Centers for Environmental Information",
    kind: Kind::Station,
    coverage: Coverage::Global,
    first_year: 1763,
    last_year: None,
    years_to_verify: false,
    step: Step::Daily,
    resolution: "a weather station (a point), not an area",
    cell_degrees: None,
    units: "mm per day",
    license: "The wind registry's code says public domain (a U.S. government work) with a citation asked; the project's scope note says no license is stated and NCEI asks to be contacted for some countries. The two disagree (to verify)",
    license_url: "https://www.ncei.noaa.gov/products/land-based-station/global-historical-climatology-network-daily",
    license_to_verify: true,
    citation: "Menne, M.J., I. Durre, B. Korzeniewski, S. McNeill, K. Thomas, X. Yin, S. Anthony, \
R. Ray, R.S. Vose, B.E. Gleason, and T.G. Houston (2012). Global Historical Climatology Network \
- Daily (GHCN-Daily), Version 3. NOAA National Climatic Data Center. doi:10.7289/V5D21VHZ.",
    access: Access::Open,
    access_note: "",
    host: "www.ncei.noaa.gov (no account)",
    size: SizeModel::PerYear {
        low: 10_000,
        high: 100_000,
    },
    built: false,
    notes: "Wind from GHCN-Daily is built; its rain is not. There is no station search in the \
code yet, and a station's record has gaps. The size is a rough guess for one station.",
};

pub const ERA5: SourceInfo = SourceInfo {
    id: "era5",
    name: "ECMWF ERA5",
    by: "ECMWF through the Copernicus Climate Data Store",
    kind: Kind::Reanalysis,
    coverage: Coverage::Global,
    first_year: 1940,
    last_year: None,
    years_to_verify: false,
    step: Step::Hourly,
    resolution: "0.25 degrees (about 25 km)",
    cell_degrees: Some(0.25),
    units: "m of water per hour (summed to mm)",
    license: "Copernicus license: free of charge, with the attribution required. A secondary source says CC BY 4.0 since July 2025 (to verify)",
    license_url: "https://cds.climate.copernicus.eu/",
    license_to_verify: true,
    citation: "Contains modified Copernicus Climate Change Service information. Hersbach, H., \
and others (2020). The ERA5 global reanalysis. Quarterly Journal of the Royal Meteorological \
Society, 146, 1999-2049. doi:10.1002/qj.3803.",
    access: Access::AccountAndToken,
    access_note: "Needs your own free Copernicus Climate Data Store account and its key",
    host: "cds.climate.copernicus.eu",
    size: SizeModel::Unknown,
    built: true,
    notes: "A weather model, not measured rain: it often rains too much in light drizzle and \
misses local storms.",
};

pub const REANALYSIS_20C: SourceInfo = SourceInfo {
    id: "20cr",
    name: "NOAA-CIRES-DOE 20th Century Reanalysis V3",
    by: "NOAA Physical Sciences Laboratory",
    kind: Kind::Reanalysis,
    coverage: Coverage::Global,
    first_year: 1836,
    last_year: Some(2015),
    years_to_verify: false,
    step: Step::Daily,
    resolution: "about 1 degree (to verify)",
    cell_degrees: Some(1.0),
    units: "no unit recorded for its rain field",
    license: "Public data of NOAA's Physical Sciences Laboratory, with the citation requested",
    license_url: "https://psl.noaa.gov/data/gridded/data.20thC_ReanV3.html",
    license_to_verify: false,
    citation: "Slivinski, L.C., and others (2019). Towards a more reliable historical \
reanalysis: Improvements for version 3 of the Twentieth Century Reanalysis system. Quarterly \
Journal of the Royal Meteorological Society, 145, 2876-2908. doi:10.1002/qj.3598. Data provided \
by the NOAA PSL, Boulder, Colorado, USA, from their website at https://psl.noaa.gov.",
    access: Access::Open,
    access_note: "",
    host: "psl.noaa.gov (no account)",
    size: SizeModel::Unknown,
    built: false,
    notes: "Listed in the project's wind registry (span 1836 to 2015). That it carries a rain \
field was not checked against the provider's page. It is a model fitted to surface pressure, so \
its rain is smooth and uncertain.",
};

pub const WORLDCLIM: SourceInfo = SourceInfo {
    id: "worldclim",
    name: "WorldClim 2.1",
    by: "WorldClim",
    kind: Kind::Climatology,
    coverage: Coverage::Global,
    first_year: 1970,
    last_year: Some(2000),
    years_to_verify: false,
    step: Step::Normals,
    resolution: "about 1 km",
    cell_degrees: Some(0.008333),
    units: "no unit recorded",
    license: "Non-commercial; redistribution not allowed (as the project's notes record it; to verify)",
    license_url: "https://www.worldclim.org/",
    license_to_verify: true,
    citation: NO_CITATION,
    access: Access::Open,
    access_note: "",
    host: "worldclim.org",
    size: SizeModel::Unknown,
    built: false,
    notes: "Averages for 1970 to 2000 only, not a series by year. Redistribution is not \
allowed, so a model that carries it could not be shared.",
};

pub const EOBS: SourceInfo = SourceInfo {
    id: "eobs",
    name: "E-OBS (ensemble mean, version 34.0e)",
    by: "Copernicus Climate Change Service, KNMI and ECA&D",
    kind: Kind::Gridded,
    coverage: Coverage::Box {
        west: -25.0,
        east: 45.0,
        south: 25.0,
        north: 71.5,
    },
    first_year: 1950,
    last_year: Some(2026),
    years_to_verify: false,
    step: Step::Daily,
    resolution: "0.1 or 0.25 degrees",
    cell_degrees: Some(0.25),
    units: "mm per day",
    license: "Strictly for non-commercial research and non-commercial education projects only (the data page, read 2026-11-24)",
    license_url: "https://surfobs.climate.copernicus.eu/dataaccess/access_eobs.php",
    license_to_verify: false,
    citation: NO_CITATION,
    access: Access::Open,
    access_note: "",
    host: "knmi-ecad-assets-prd.s3.amazonaws.com (no account)",
    size: SizeModel::WholeFile { bytes: 742_468_256 },
    built: false,
    notes: "Measured 2026-11-24: the 1950 to mid-2026 rain file is 742 MB at 0.25 degrees and 3.18 GB at 0.1 degrees, \
HDF5 (NetCDF4) files; the server accepts byte ranges but reading a window needs an HDF5 \
reader that Logos does not have. The Europe box (25 N to 71.5 N, 25 W to 45 E) is from memory, \
to verify. A model that carries it may be non-commercial only.",
};

pub const CHELSA_TRACE21K: SourceInfo = SourceInfo {
    id: "chelsa-trace21k",
    name: "CHELSA-TraCE21k",
    by: "the CHELSA project (no byline recorded)",
    kind: Kind::PaleoClimatology,
    coverage: Coverage::Global,
    first_year: -20000,
    last_year: Some(1989),
    years_to_verify: true,
    step: Step::Century,
    resolution: "about 1 km",
    cell_degrees: Some(0.008333),
    units: "no unit recorded",
    license: "Licenses disagree between the project's notes: to verify",
    license_url: "https://chelsa-climate.org/",
    license_to_verify: true,
    citation: NO_CITATION,
    access: Access::Open,
    access_note: "",
    host: "chelsa-climate.org",
    size: SizeModel::Unknown,
    built: false,
    notes: "The project's notes record only: about 1 km, 100-year steps. The first and last \
years here are approximate and to verify. It is the one source in the list that reaches \
archaeological periods; a hundred-year step cannot show one dry year.",
};

pub const IMERG: SourceInfo = SourceInfo {
    id: "imerg",
    name: "NASA GPM IMERG",
    by: "NASA",
    kind: Kind::Gridded,
    coverage: Coverage::Lat {
        north: 90.0,
        south: -90.0,
    },
    first_year: 2000,
    last_year: None,
    years_to_verify: true,
    step: Step::Daily,
    resolution: "0.1 degrees (to verify)",
    cell_degrees: Some(0.1),
    units: "mm per day (to verify)",
    license: "Not read: to verify",
    license_url: "https://gpm.nasa.gov/data/imerg",
    license_to_verify: true,
    citation: NO_CITATION,
    access: Access::Registration,
    access_note: "Needs your own free NASA Earthdata registration",
    host: "gpm.nasa.gov",
    size: SizeModel::Unknown,
    built: false,
    notes: "The project's notes record only that it needs registration. The first year, \
resolution and units are from memory, to verify.",
};

pub const PRISM: SourceInfo = SourceInfo {
    id: "prism",
    name: "PRISM",
    by: "PRISM Climate Group, Oregon State University",
    kind: Kind::Gridded,
    coverage: Coverage::Box {
        west: -125.0,
        east: -66.5,
        south: 24.0,
        north: 50.0,
    },
    first_year: 1895,
    last_year: None,
    years_to_verify: true,
    step: Step::Monthly,
    resolution: "about 4 km (to verify)",
    cell_degrees: Some(0.041667),
    units: "mm per month (to verify)",
    license: "Not read: to verify",
    license_url: "https://prism.oregonstate.edu/",
    license_to_verify: true,
    citation: NO_CITATION,
    access: Access::Open,
    access_note: "",
    host: "prism.oregonstate.edu",
    size: SizeModel::Unknown,
    built: false,
    notes: "Contiguous United States. Nothing about PRISM is in the project's notes; the \
years, box, resolution and access are from memory and were not checked.",
};

pub const DAYMET: SourceInfo = SourceInfo {
    id: "daymet",
    name: "Daymet",
    by: "ORNL DAAC (NASA)",
    kind: Kind::Gridded,
    coverage: Coverage::Box {
        west: -179.0,
        east: -52.0,
        south: 14.0,
        north: 83.0,
    },
    first_year: 1980,
    last_year: None,
    years_to_verify: true,
    step: Step::Daily,
    resolution: "1 km (to verify)",
    cell_degrees: Some(0.01),
    units: "mm per day (to verify)",
    license: "Not read: to verify",
    license_url: "https://daymet.ornl.gov/",
    license_to_verify: true,
    citation: NO_CITATION,
    access: Access::Open,
    access_note: "",
    host: "daymet.ornl.gov",
    size: SizeModel::Unknown,
    built: false,
    notes: "North America. Nothing about Daymet is in the project's notes; the years, box, \
resolution and access are from memory and were not checked.",
};

pub const GRIDMET: SourceInfo = SourceInfo {
    id: "gridmet",
    name: "gridMET",
    by: "University of Idaho (Climatology Lab)",
    kind: Kind::Gridded,
    coverage: Coverage::Box {
        west: -125.0,
        east: -66.5,
        south: 24.0,
        north: 50.0,
    },
    first_year: 1979,
    last_year: None,
    years_to_verify: true,
    step: Step::Daily,
    resolution: "about 4 km (to verify)",
    cell_degrees: Some(0.041667),
    units: "mm per day (to verify)",
    license: "Not read: to verify",
    license_url: "https://www.climatologylab.org/gridmet.html",
    license_to_verify: true,
    citation: NO_CITATION,
    access: Access::Open,
    access_note: "",
    host: "climatologylab.org",
    size: SizeModel::Unknown,
    built: false,
    notes: "Contiguous United States. Nothing about gridMET is in the project's notes; the \
years, box, resolution and access are from memory and were not checked.",
};

/// Every source: the built ones first, then those that need nothing, then those that need an
/// account.
pub const ALL: [&SourceInfo; 13] = [
    &CHIRPS3,
    &CHIRPS2,
    &GPCC,
    &GHCN_DAILY,
    &REANALYSIS_20C,
    &EOBS,
    &PRISM,
    &DAYMET,
    &GRIDMET,
    &CHELSA_TRACE21K,
    &WORLDCLIM,
    &ERA5,
    &IMERG,
];

pub fn source(id: &str) -> Option<&'static SourceInfo> {
    ALL.iter().copied().find(|s| s.id == id)
}

/// The years a model with no era gets by default; the full range stays selectable.
pub const MODERN_DEFAULT: (i32, i32) = (2016, 2020);

/// The default span: the model's era (or the span of its era set), or 1991 to 2020 for a
/// modern model with no era. An archaeological model needs its own period, not the modern one.
pub fn default_span(eras: &[(i32, i32)]) -> (i32, i32) {
    let first = eras.iter().map(|e| e.0.min(e.1)).min();
    let last = eras.iter().map(|e| e.0.max(e.1)).max();
    match (first, last) {
        (Some(a), Some(b)) => (a, b),
        _ => MODERN_DEFAULT,
    }
}

/// How the source's years meet the years asked for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Fit {
    /// Every year asked for is covered.
    Whole,
    /// Only these years are (inside the span asked for).
    Part { from: i32, to: i32 },
    /// The place is outside where the source covers.
    OutsidePlace,
    /// None of the years asked for are in the source's years.
    OutsideEra,
}

/// Whether the user can get it now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AccessState {
    /// Built, and needs no account.
    Ready,
    /// Built or not, it needs the user's own account, token or registration.
    NeedsAccount,
    /// Nothing in Logos fetches it yet.
    NotBuilt,
}

impl AccessState {
    /// The words for the state.
    pub fn words(self) -> &'static str {
        match self {
            AccessState::Ready => "ready",
            AccessState::NeedsAccount => "needs your account",
            AccessState::NotBuilt => "coming soon",
        }
    }
}

/// One source, judged for one place and one span.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Assessment {
    pub info: SourceInfo,
    pub fit: Fit,
    pub access_state: AccessState,
    /// "ready", "needs your account", "coming soon".
    pub access_words: &'static str,
    /// One plain sentence about the fit.
    pub message: String,
    /// The download estimate for the years it covers, low and high bytes; `None` when unknown.
    pub bytes: Option<(u64, u64)>,
    /// Usable now: it fits (whole or part) and is `ready`.
    pub usable_now: bool,
    /// What its grid makes of the place (`None` for weather stations, or when the place is outside it).
    pub grid: Option<GridInfo>,
}

/// A box in degrees.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct BoxDeg {
    pub west: f64,
    pub east: f64,
    pub south: f64,
    pub north: f64,
}

/// What a source's grid makes of a place: how many cells the place holds, said in plain words,
/// and, when the box is smaller than about two cells either way, a box where the source varies.
/// Nothing is interpolated: a series is the mean of the cells inside the box (the one cell that
/// holds the place when it is smaller than a cell), and the model reads that one series.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GridInfo {
    pub cell_degrees: f64,
    /// One cell's width and height in kilometers at the place's latitude.
    pub cell_km: (f64, f64),
    /// About how many cells (columns, rows) lie in the box; at least 1 by 1.
    pub cells: (u32, u32),
    /// Plain words for the user.
    pub words: String,
    /// The box has fewer than two cells in one direction (a regional box is better).
    pub small: bool,
    /// The same center, widened to 3 cells by 2 (never smaller than the user's box); present when `small`.
    pub suggested_box: Option<BoxDeg>,
    /// The width and height in km of a box of 3 by 2 cells here: the least that gives rain that varies.
    pub min_useful_box_km: (f64, f64),
}

const KM_PER_DEGREE: f64 = 111.0;

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// The grid's effect on `area` for a source with `cell_degrees` cells.
pub fn grid_info(cell_degrees: f64, area: Envelope) -> GridInfo {
    let lat = (area.min_y + area.max_y) / 2.0;
    let km_w = KM_PER_DEGREE * lat.to_radians().cos().max(0.01) * cell_degrees;
    let km_h = KM_PER_DEGREE * cell_degrees;
    let (w, h) = (area.max_x - area.min_x, area.max_y - area.min_y);
    let count = |span: f64| ((span / cell_degrees + 1e-9).floor() as u32).max(1);
    let cells = (count(w), count(h));
    let small = cells.0 < 2 || cells.1 < 2;
    let deg = trim_deg(cell_degrees);
    let size = format!("about {} by {} km", km_w.round(), km_h.round());
    let words = if cells == (1, 1) {
        format!(
            "One value for the whole place: the place is inside one {deg} degree cell ({size}), so every patch gets the same rain."
        )
    } else {
        format!(
            "About {} x {} cells of {deg} degree ({size} each), averaged into one rain series for the whole place; every patch gets that series. Nothing is interpolated.",
            cells.0, cells.1
        )
    };
    let suggested_box = small.then(|| {
        let (nw, nh) = ((3.0 * cell_degrees).max(w), (2.0 * cell_degrees).max(h));
        let cx = (area.min_x + area.max_x) / 2.0;
        let cy = (area.min_y + area.max_y) / 2.0;
        // Keep the center, and slide the box back inside the map if it would stick out.
        let west = (cx - nw / 2.0).clamp(-180.0, (180.0 - nw).max(-180.0));
        let south = (cy - nh / 2.0).clamp(-90.0, (90.0 - nh).max(-90.0));
        BoxDeg {
            west,
            east: west + nw,
            south,
            north: south + nh,
        }
    });
    GridInfo {
        cell_degrees,
        cell_km: (round1(km_w), round1(km_h)),
        cells,
        words,
        small,
        suggested_box,
        min_useful_box_km: (round1(3.0 * km_w), round1(2.0 * km_h)),
    }
}

fn trim_deg(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The access state of a source.
pub fn access_state(s: &SourceInfo) -> AccessState {
    if !s.built {
        AccessState::NotBuilt
    } else if s.access != Access::Open {
        AccessState::NeedsAccount
    } else {
        AccessState::Ready
    }
}

/// The last year a source holds, given the newest year there is data for.
fn effective_last(s: &SourceInfo, latest_year: i32) -> i32 {
    s.last_year.unwrap_or(latest_year)
}

/// How one source meets a place and a span.
pub fn assess(
    s: &'static SourceInfo,
    area: Envelope,
    years: (i32, i32),
    latest_year: i32,
) -> Assessment {
    let (from, to) = (years.0.min(years.1), years.0.max(years.1));
    let last = effective_last(s, latest_year);
    let access_state = access_state(s);
    let (fit, message) = if !s.coverage.contains(area) {
        (
            Fit::OutsidePlace,
            format!(
                "Covers {} only; this place reaches {} to {} N and {} to {} E.",
                s.coverage.words(),
                trim(area.min_y),
                trim(area.max_y),
                trim(area.min_x),
                trim(area.max_x)
            ),
        )
    } else if to < s.first_year || from > last {
        (
            Fit::OutsideEra,
            format!(
                "Holds {} to {}; nothing for {} to {}.",
                year_words(s.first_year),
                year_words(last),
                year_words(from),
                year_words(to)
            ),
        )
    } else if from >= s.first_year && to <= last {
        (
            Fit::Whole,
            format!(
                "Covers all of {} to {}{}.",
                year_words(from),
                year_words(to),
                step_note(s)
            ),
        )
    } else {
        let (a, b) = (from.max(s.first_year), to.min(last));
        let mut gaps = Vec::new();
        if from < a {
            gaps.push(format!("{} to {}", year_words(from), year_words(a - 1)));
        }
        if to > b {
            gaps.push(format!("{} to {}", year_words(b + 1), year_words(to)));
        }
        (
            Fit::Part { from: a, to: b },
            format!(
                "Covers {} to {} of the {} to {} asked for, not {}{}.",
                year_words(a),
                year_words(b),
                year_words(from),
                year_words(to),
                gaps.join(" or "),
                step_note(s)
            ),
        )
    };
    let span = match fit {
        Fit::Whole => Some((from, to)),
        Fit::Part { from, to } => Some((from, to)),
        _ => None,
    };
    // CHIRPS v3 is read in pieces, so what it costs depends on how tall the place is: the number is
    // the one the download itself works out (`chirps::estimate`), the same the data panel shows.
    let bytes = span.and_then(|sp| {
        if s.id == "chirps3" {
            let e = super::chirps::estimate(
                super::chirps::Version::V3,
                area,
                sp,
                &super::chirps::Pace::default(),
            );
            Some((e.bytes_low, e.bytes_high))
        } else {
            s.size.estimate(sp)
        }
    });
    let fits = span.is_some();
    Assessment {
        info: *s,
        usable_now: fits && access_state == AccessState::Ready,
        access_words: access_state.words(),
        access_state,
        fit,
        message,
        bytes,
        grid: s
            .cell_degrees
            .filter(|_| s.coverage.contains(area))
            .map(|c| grid_info(c, area)),
    }
}

fn step_note(s: &SourceInfo) -> &'static str {
    match s.step {
        Step::Century => " (one value per hundred years)",
        Step::Normals => " (averages for a reference period, not each year)",
        _ => "",
    }
}

/// The registry for one place and span.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub from: i32,
    pub to: i32,
    /// Every source, the usable ones first.
    pub sources: Vec<Assessment>,
    /// The id of the source to preselect: a built, ready source that covers the whole span, else
    /// the one that covers most of it; `None` when no source Logos can fetch covers any of it.
    pub default_source: Option<&'static str>,
    /// Said in plain words when `default_source` is `None`, or only part of the span can be had.
    pub message: Option<String>,
}

/// Every source for `area` over `years`, judged and ordered. `latest_year` is the newest year
/// with data (this year, or last); pass it in so that tests do not depend on the clock.
pub fn for_place(area: Envelope, years: (i32, i32), latest_year: i32) -> Report {
    let (from, to) = (years.0.min(years.1), years.0.max(years.1));
    let mut list: Vec<(usize, Assessment)> = ALL
        .iter()
        .enumerate()
        .map(|(i, s)| (i, assess(s, area, (from, to), latest_year)))
        .collect();
    let rank = |a: &Assessment| -> (u8, u8, u8) {
        let fit = match a.fit {
            Fit::Whole => 0,
            Fit::Part { .. } => 1,
            Fit::OutsideEra => 2,
            Fit::OutsidePlace => 3,
        };
        let access = match a.access_state {
            AccessState::Ready => 0,
            AccessState::NeedsAccount => 1,
            AccessState::NotBuilt => 2,
        };
        (u8::from(fit >= 2), access, fit)
    };
    list.sort_by_key(|(i, a)| (rank(a), *i));
    let sources: Vec<Assessment> = list.into_iter().map(|(_, a)| a).collect();

    let whole = sources.iter().find(|a| a.usable_now && a.fit == Fit::Whole);
    let part = sources.iter().find(|a| a.usable_now);
    let default_source = whole.or(part).map(|a| a.info.id);
    let message = if whole.is_some() {
        None
    } else {
        let later: Vec<String> = sources
            .iter()
            .filter(|a| matches!(a.fit, Fit::Whole | Fit::Part { .. }) && !a.usable_now)
            .map(|a| format!("{} ({})", a.info.name, a.access_words))
            .collect();
        let offer = if later.is_empty() {
            "No source in the list covers this place and period at all.".to_string()
        } else {
            format!(
                "Sources that cover it but cannot be fetched yet: {}.",
                later.join("; ")
            )
        };
        Some(match part {
            Some(p) => format!(
                "No source Logos can fetch covers all of {} to {}. {} covers part of it: {}. {offer}",
                year_words(from),
                year_words(to),
                p.info.name,
                p.message
            ),
            None => format!(
                "No rain source Logos can fetch today covers {} to {} for this place, so the model gets no rain series rather than made-up numbers. {offer}",
                year_words(from),
                year_words(to)
            ),
        })
    };
    Report {
        from,
        to,
        sources,
        default_source,
        message,
    }
}

#[cfg(test)]
mod tests;
