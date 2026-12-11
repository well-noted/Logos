//! Wind erosion: soil lifted, carried along the wind and laid down, in steps of a day to a
//! month, with an account of every kilogram.
//!
//! **The method** is the Revised Wind Erosion Equation, RWEQ (Fryrear and others 1998), with its
//! equations as Fryrear, Chen and Lester (2001) print them. For a period of at most 15 days
//! RWEQ gives a field two numbers from its weather, soil, roughness and crop factors,
//! `x = WF × EF × SCF × K' × COG`: the most soil the wind can carry across a meter of field
//! width, `Qmax = 109.8 x` (kg/m), and the critical field length `s = 150.71 x^-0.3711` (m).
//! The soil carried at a distance `d` downwind of the field's upwind edge is
//!
//! ```text
//! Q(d) = Qmax (1 - exp(-(d / s)²))
//! ```
//!
//! Each factor is a function of this module with its equation in its documentation.
//!
//! **The chain along the wind is ours, not RWEQ's.** RWEQ is published for one field of uniform
//! ground. A landscape has plowed fields, grass and shelter side by side, so each cell has its
//! own `Qmax` and `s`, and the module carries the transport `Q` from cell to cell along the
//! wind. For a wind from one of the eight headings, cells are visited in the order the wind
//! reaches them. A cell receives `Q_in` from the cell upwind and:
//!
//! 1. where `Q_in < Qmax`, the wind picks soil up. The distance at which this cell's own curve
//!    would already carry `Q_in` is `d = s sqrt(-ln(1 - Q_in / Qmax))`, and after crossing the
//!    cell (a length `L`: the cell size, or the cell size times the square root of 2 on a
//!    diagonal) the curve carries `Qmax (1 - exp(-((d + L) / s)²))`. The difference is what the
//!    cell gives up, less what it doesn't have (`available`). A share of it (`fine_share`) goes
//!    into suspension at once and is the cell's dust; the rest joins the transport.
//! 2. where `Q_in >= Qmax`, the wind arrives carrying more than it can carry here: the excess
//!    is laid down in the cell and `Qmax` goes on. Grass, stubble and sheltered ground have a
//!    small `Qmax`, so they take the soil that plowed fields upwind sent.
//!
//! Over uniform ground with no suspension, step 1 repeated is RWEQ's own curve, for any number
//! of cells. Across changing ground the chain is an assumption of this module, a usual way to
//! extend a saturating transport law, with no published result behind it; the tests check its
//! limits and its mass balance, not its truth on mixed ground.
//!
//! A cell's lane is as wide as its area over `L`, so the kilograms a cell loses are the rise in
//! `Q` times that width, and its loss per square meter is the rise in `Q` over `L`.
//!
//! **A step** ([`step`]) splits its days into equal periods of at most 15, and for each of the
//! eight headings in order (0, 45, ..., 315) takes the periods one after another: the wind from
//! a heading is swept with a period's weather, and its losses and deposits count by the
//! heading's share of the rose. The speeds of the period are the equal-probability bins of a Weibull distribution
//! ([`weibull_bins`]), which enter RWEQ's weather factor as its wind values do, summed by rank.
//! Shelter cuts the wind at a cell before the weather factor.
//!
//! **The second law**, [`Law::ChepilWeq`], is the Wind Erosion Equation's first three steps
//! with Chepil's climatic factor, for each cell by itself: no transport and no deposit. Of the
//! surface it takes the erodibility index, the ridge factor, the cover, snow and shelter. It is
//! kept as a check on the first.
//!
//! **The same bits everywhere**: sums over headings, periods, bins and cells are taken in a
//! fixed order; logarithms and exponentials are [`strict`]'s; a power is `exp(y ln x)`; the
//! square root is IEEE's, which is the same on every machine. Nothing here draws a random
//! number.
//!
//! **Sources**, all papers; no program's source was read (not WEPS, SWEEP or RWEQ's own):
//!
//! - Fryrear, D. W., Saleh, A., Bilbro, J. D., Schomberg, H. M., Stout, J. E., & Zobeck, T. M.
//!   (1998). Revised Wind Erosion Equation (RWEQ). USDA-ARS Technical Bulletin 1.
//! - Fryrear, D. W., Chen, W., & Lester, C. (2001). Revised wind erosion equation. Annals of
//!   Arid Zone, 40(3), 265-279.
//! - Chepil, W. S., Siddoway, F. H., & Armbrust, D. V. (1962). Climatic factor for estimating
//!   wind erodibility of farm fields. Journal of Soil and Water Conservation, 17(4), 162-165.
//! - Woodruff, N. P., & Siddoway, F. H. (1965). A wind erosion equation. Soil Science Society
//!   of America Proceedings, 29(5), 602-608.
//! - Woodruff, N. P., & Armbrust, D. V. (1968). A monthly climatic factor for the wind erosion
//!   equation. Journal of Soil and Water Conservation, 23(3), 103-104.
//!
//! The ecology process library (`crates/logos-capabilities/src/ecology.rs`) has the same
//! equations as NetLogo code for one patch; `tests/wind.rs` holds this module to those
//! equations, written out again there, to 1e-9 on the library's own test values.

use crate::erosion::Moved;
use crate::grid::{Error, Grid, HEADINGS, NEIGHBORS};
use crate::strict;
use crate::water::Field;

/// RWEQ's threshold wind, m/s at 2 m (Fryrear, Chen and Lester 2001, equation 1).
pub const THRESHOLD_2M: f64 = 5.0;

/// RWEQ's periods are at most this many days.
pub const PERIOD_DAYS: f64 = 15.0;

/// `Qmax = 109.8 x`, kg/m (Fryrear, Chen and Lester 2001).
pub const QMAX_FACTOR: f64 = 109.8;

/// `s = 150.71 x^-0.3711`, m (Fryrear, Chen and Lester 2001).
pub const S_FACTOR: f64 = 150.71;

/// The exponent of `x` in the critical field length.
pub const S_EXPONENT: f64 = -0.3711;

/// The density of air the weather factor takes unless told, kg/m³: the International Standard
/// Atmosphere at sea level and 15 °C, as the ecology library does.
pub const AIR_DENSITY: f64 = 1.225;

/// Gravity in RWEQ's weather factor, m/s². The ecology library's value, kept so that the two
/// agree; it is not [`crate::water::GRAVITY`].
pub const RWEQ_GRAVITY: f64 = 9.81;

/// One short ton per acre, in kg/m².
pub const TON_PER_ACRE: f64 = 0.22417;

/// Meters per second in miles per hour.
pub const MPH: f64 = 2.23694;

/// Days in the year the Wind Erosion Equation's yearly loss is spread over.
pub const YEAR_DAYS: f64 = 365.25;

/// How far a barrier's shelter reaches downwind, in barrier heights, under
/// [`BarrierLaw::Linear`] unless told.
pub const BARRIER_REACH: f64 = 20.0;

/// The farthest a barrier protects under [`BarrierLaw::OpticalDensity`], in barrier heights
/// (Fryrear, Chen and Lester 2001, p. 272).
pub const BARRIER_LIMIT: f64 = 30.0;

/// The coefficient of the potential evapotranspiration in RWEQ's soil wetness, as Fryrear,
/// Chen and Lester (2001) print their equation 5: `ETp = 0.00162 (SR / 58.5) (DT + 17.8)`.
///
/// **This may be a misprint for 0.0162.** With the printed value, 15 days of 22 MJ/m² a day at
/// 18 °C evaporate under 8 mm, where a potential evapotranspiration of that sun is nearer 80
/// mm; ten times the coefficient gives 78 mm. The module takes the paper as printed, as the
/// ecology library does, so that the two agree, and [`Weather::evaporation_coefficient`] lets a
/// model take the other. The source of the equation (Samani and Pessarakli 1986) was not read.
pub const ETP_COEFFICIENT: f64 = 0.00162;

/// The most bins a step's wind speeds are taken in, and the most periods a step is split
/// into: more is refused, as a mistake.
const MOST_BINS: usize = 10_000;
const MOST_PERIODS: f64 = 10_000.0;

/// How many equal parts of a cell's length the shelter of a barrier is averaged over.
const SHELTER_PARTS: usize = 8;

/// `x^y` for `x >= 0`: `exp(y ln x)`, and 0 for `x = 0`.
fn raise(x: f64, y: f64) -> f64 {
    if x > 0.0 {
        strict::exp(y * strict::log(x))
    } else {
        0.0
    }
}

/// `value` kept within 0 to 1.
fn unit(value: f64) -> f64 {
    value.clamp(0.0, 1.0)
}

// ---- The factors, each from its paper ---------------------------------------------------------

/// RWEQ's wind value `U2 (U2 - Ut)²` for a wind `u2` at 2 m above the threshold `threshold`,
/// and 0 at or below it (Fryrear, Chen and Lester 2001, equation 1).
pub fn wind_value(u2: f64, threshold: f64) -> f64 {
    if u2 <= threshold {
        0.0
    } else {
        u2 * (u2 - threshold) * (u2 - threshold)
    }
}

/// What a wind at 10 m is multiplied by to give the wind at 2 m, by the logarithmic wind
/// profile over ground of roughness length `roughness_length` (m, kept within 0.000001 to 1):
/// `ln(2 / z0) / ln(10 / z0)`. RWEQ's papers don't print their conversion; this is the ecology
/// library's.
pub fn to_two_meters(roughness_length: f64) -> f64 {
    let z0 = roughness_length.clamp(0.000_001, 1.0);
    strict::log(2.0 / z0) / strict::log(10.0 / z0)
}

/// RWEQ's soil wetness factor `SW = (ETp - R Rd / Nd) / ETp`, within 0 to 1: 1 on soil the
/// period dries, 0 when more rain falls than can evaporate (Fryrear, Chen and Lester 2001,
/// equation 4), with the potential evapotranspiration `ETp = 0.00162 (SR / 58.5) (T + 17.8)`
/// (equation 5, after Samani and Pessarakli 1986). `rain` is the period's rain in mm,
/// `rain_days` its days with rain, `temperature` its mean in °C, `solar` its solar radiation in
/// MJ/m² (the equation takes cal/cm²: 1 cal/cm² is 0.04184 MJ/m²) and `days` its length.
/// No rain gives 1, whatever the period before was like (the paper, p. 268). The coefficient
/// is the paper's as printed, [`ETP_COEFFICIENT`]; [`soil_wetness_with`] takes another.
pub fn soil_wetness(rain: f64, rain_days: f64, temperature: f64, solar: f64, days: f64) -> f64 {
    soil_wetness_with(ETP_COEFFICIENT, rain, rain_days, temperature, solar, days)
}

/// [`soil_wetness`] with the coefficient of the potential evapotranspiration given.
pub fn soil_wetness_with(
    coefficient: f64,
    rain: f64,
    rain_days: f64,
    temperature: f64,
    solar: f64,
    days: f64,
) -> f64 {
    if rain <= 0.0 {
        return 1.0;
    }
    let et = coefficient * ((solar / 0.04184) / 58.5) * (temperature + 17.8);
    if et <= 0.0 || days <= 0.0 {
        return 0.0;
    }
    unit((et - rain * rain_days / days) / et)
}

/// RWEQ's erodible fraction of the soil from its texture, within 0 to 1:
/// `EF = (29.09 + 0.31 Sa + 0.17 Si + 0.33 Sa/Cl - 2.59 OM - 0.95 CaCO3) / 100`, each in
/// percent (Fryrear, Chen and Lester 2001, equation 6). Clay under 0.1 percent counts as 0.1.
pub fn erodible_fraction(sand: f64, silt: f64, clay: f64, organic_matter: f64, caco3: f64) -> f64 {
    let clay = if clay < 0.1 { 0.1 } else { clay };
    unit(
        (29.09 + 0.31 * sand + 0.17 * silt + 0.33 * sand / clay
            - 2.59 * organic_matter
            - 0.95 * caco3)
            / 100.0,
    )
}

/// RWEQ's soil crust factor `SCF = 1 / (1 + 0.0066 Cl² + 0.021 OM²)` (Fryrear, Chen and Lester
/// 2001, equation 7), and 1 where clay is under 5 percent. The paper also sets it to 1 right
/// after tillage, until more than 12 mm of rain has fallen (p. 269): a model that tracks
/// tillage gives [`Surface::crust`] itself.
pub fn crust_factor(clay: f64, organic_matter: f64) -> f64 {
    if clay < 5.0 {
        1.0
    } else {
        1.0 / (1.0 + 0.0066 * clay * clay + 0.021 * organic_matter * organic_matter)
    }
}

/// RWEQ's soil roughness factor `K' = exp(1.86 Krmod - 2.41 Krmod^0.934 - 0.124 Crr)`, with
/// `Krmod = Rc Kr`, the ridge roughness `Kr = 4 RH² / RS` (ridge height and spacing in cm) and
/// `Rc = 1 - 0.00032 A - 0.000349 A² + 0.00000258 A³` for a wind at `angle` degrees to the
/// ridges, 0 being straight across them and 90 along them (Fryrear, Chen and Lester 2001,
/// equations 8, 10 and 11). `random_roughness` is the random roughness of clods, `Crr`. A
/// smooth field gives 1.
///
/// The ridge term `1.86 Krmod - 2.41 Krmod^0.934` falls to its least at `Krmod` near 18 (a
/// factor of about 0.1) and, as printed, rises again beyond, past 1 from about 50: ridges
/// 20 cm high and 10 cm apart would raise erosion a billion times. That is the fitted curve
/// outside its data. Here `Krmod` beyond the least is held there, so that rougher ridges never
/// protect less; the holding is this module's, not the paper's.
pub fn roughness_factor(
    ridge_height: f64,
    ridge_spacing: f64,
    angle: f64,
    random_roughness: f64,
) -> f64 {
    let kr = if ridge_spacing > 0.0 {
        4.0 * ridge_height * ridge_height / ridge_spacing
    } else {
        0.0
    };
    let a = angle.clamp(0.0, 90.0);
    let rc = 1.0 - 0.00032 * a - 0.000349 * a * a + 0.000_002_58 * a * a * a;
    let krm = if rc * kr > 0.0 { rc * kr } else { 0.0 };
    // Where the ridge term is least: 1.86 = 2.41 × 0.934 × Krmod^-0.066.
    let most = raise(2.41 * 0.934 / 1.86, 1.0 / (1.0 - 0.934));
    let krm = if krm > most { most } else { krm };
    let crr = if random_roughness > 0.0 {
        random_roughness
    } else {
        0.0
    };
    strict::exp(1.86 * krm - 2.41 * raise(krm, 0.934) - 0.124 * crr)
}

/// RWEQ's combined crop factor `COG = SLRf × SLRs × SLRc`: flat residue covering
/// `residue_cover` percent of the ground, `exp(-0.0438 SC)`; standing residue of silhouette
/// area `silhouette` (cm² per m²), `exp(-0.0344 SA^0.6413)`; and a growing crop's canopy
/// covering the share `canopy` (0 to 1) of the ground, `exp(-5.614 cc^0.7366)` (Fryrear, Chen
/// and Lester 2001, equations 15, 16 and 18). Bare ground gives 1.
pub fn crop_factor(residue_cover: f64, silhouette: f64, canopy: f64) -> f64 {
    let flat = if residue_cover > 0.0 {
        residue_cover
    } else {
        0.0
    };
    let standing = if silhouette > 0.0 { silhouette } else { 0.0 };
    strict::exp(-0.0438 * flat)
        * strict::exp(-0.0344 * raise(standing, 0.6413))
        * strict::exp(-5.614 * raise(unit(canopy), 0.7366))
}

/// RWEQ's transport capacity and critical field length for the product of its factors
/// `x = WF × EF × SCF × K' × COG`: `(Qmax, s) = (109.8 x, 150.71 x^-0.3711)`, in kg/m and m
/// (Fryrear, Chen and Lester 2001, equations 23 and 24). Where `x` is not positive nothing can be carried: both
/// are 0.
pub fn transport_capacity(x: f64) -> (f64, f64) {
    if x > 0.0 {
        (QMAX_FACTOR * x, S_FACTOR * raise(x, S_EXPONENT))
    } else {
        (0.0, 0.0)
    }
}

/// RWEQ's transport at a distance `distance` meters downwind of the upwind edge of uniform
/// ground: `Q = Qmax (1 - exp(-(distance / s)²))`, kg/m (Fryrear, Chen and Lester 2001,
/// equation 22).
pub fn transport_at(qmax: f64, s: f64, distance: f64) -> f64 {
    if qmax > 0.0 && s > 0.0 && distance > 0.0 {
        let ratio = distance / s;
        qmax * (1.0 - strict::exp(-(ratio * ratio)))
    } else {
        0.0
    }
}

/// RWEQ's mean soil loss over a field `length` meters long, kg/m²: `Q(length) / length`, as the
/// paper computes average soil loss from mass transport and as the ecology library's
/// `erosion-rweq-field-loss` does. A length under 1 m counts as 1 m.
pub fn field_loss(x: f64, length: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    let length = if length < 1.0 { 1.0 } else { length };
    let (qmax, s) = transport_capacity(x);
    transport_at(qmax, s, length) / length
}

/// The share by which a barrier cuts the wind at `distance` barrier heights downwind of it:
/// `max_cut` beside the barrier, falling in a straight line to nothing at `reach` heights.
/// This is the Dust Bowl model's rule, not a published shelter law ([`barrier_wind`] is one).
pub fn shelter_cut(distance: f64, max_cut: f64, reach: f64) -> f64 {
    if distance >= 0.0 && distance < reach && reach > 0.0 {
        unit(max_cut) * (1.0 - distance / reach)
    } else {
        0.0
    }
}

/// The share of the upwind wind speed left at `distance` barrier heights downwind of a barrier
/// of optical density `optical_density` percent (28 to 100 in the paper; kept within 0 to
/// 100): `exp(-OD^0.423 × DD^-1.098)`, RWEQ's `PUV / 100` (Fryrear, Chen and Lester 2001,
/// equation 19, which they credit to J. D. Bilbro, from Sturrock 1969 and 1972). Nothing gets
/// through at the barrier itself, and the wind is whole again past 30 heights
/// ([`BARRIER_LIMIT`], the paper's limit) and upwind of the barrier.
pub fn barrier_wind(optical_density: f64, distance: f64) -> f64 {
    if !(0.0..=BARRIER_LIMIT).contains(&distance) {
        return 1.0;
    }
    let density = optical_density.clamp(0.0, 100.0);
    if distance == 0.0 {
        return if density > 0.0 { 0.0 } else { 1.0 };
    }
    unit(strict::exp(
        -(raise(density, 0.423) * raise(distance, -1.098)),
    ))
}

/// The soil erodibility `I`, tons per acre a year, that the Natural Resources Conservation
/// Service assigns to a soil survey's wind erodibility group: `"1"` to `"8"` and `"4L"`
/// (National Agronomy Manual, Part 502, 190-V-NAM 3rd edition, October 2002, Table 502-2,
/// which lists groups 1 to 7; group 8, soils that don't blow, is 0 in the state technical
/// guides). The manual lists group 1 at 310, 250, 220, 180 and 160; the state guides say it
/// runs from 160 for coarse sands to 310 for very fine sands, with 220, given here, as the
/// average. Each value is Woodruff and Siddoway's (1965) Table 1 at the
/// group's percent of dry aggregates over 0.84 mm ([`weq_erodibility`]). `None` for a name
/// that is not a group. A soil survey's own index for a soil, where it has one, is better
/// than the group's.
pub fn weg_index(group: &str) -> Option<f64> {
    match group.trim() {
        "1" => Some(220.0),
        "2" => Some(134.0),
        "3" | "4" | "4L" | "4l" => Some(86.0),
        "5" => Some(56.0),
        "6" => Some(48.0),
        "7" => Some(38.0),
        "8" => Some(0.0),
        _ => None,
    }
}

/// Thornthwaite's (1931) annual precipitation-evaporation index P-E from twelve months'
/// precipitation (mm) and mean temperature (°C): the sum of `115 (P / (T - 10))^(10/9)`, `P` in
/// inches and `T` in °F (Woodruff and Siddoway 1965), with `P` at least 0.5 inch and `T` at
/// least 28.4 °F as the index is usually computed for the climatic factor (the papers don't
/// give the floors; the ecology library takes the same).
pub fn thornthwaite_pe(precipitation: &[f64; 12], temperature: &[f64; 12]) -> f64 {
    let mut sum = 0.0;
    for month in 0..12 {
        let inches = precipitation[month] / 25.4;
        let p = if inches < 0.5 { 0.5 } else { inches };
        let fahrenheit = temperature[month] * 1.8 + 32.0;
        let t = if fahrenheit < 28.4 { 28.4 } else { fahrenheit };
        sum += 115.0 * raise(p / (t - 10.0), 10.0 / 9.0);
    }
    sum
}

/// Chepil, Siddoway and Armbrust's (1962) climatic factor `C = 34.483 V³ / (P-E)²`, a percent
/// of the wind erosion climate of Garden City, Kansas, for a mean wind `speed` (m/s; the
/// equation takes miles per hour) and Thornthwaite's index `pe` (at least 1). Woodruff and
/// Armbrust (1968) take the month's mean wind with the year's index for a monthly factor.
pub fn climatic_factor(speed: f64, pe: f64) -> f64 {
    let v = if speed > 0.0 { speed * MPH } else { 0.0 };
    let pe = if pe < 1.0 { 1.0 } else { pe };
    34.483 * v * v * v / (pe * pe)
}

/// Woodruff and Siddoway's (1965) Table 1: the soil erodibility `I`, tons per acre a year, for
/// each whole percent from 0 to 80 of dry soil fractions over 0.84 mm.
const ERODIBILITY: [f64; 81] = [
    310.0, 310.0, 250.0, 220.0, 195.0, 180.0, 170.0, 160.0, 150.0, 140.0, 134.0, 131.0, 128.0,
    125.0, 121.0, 117.0, 113.0, 109.0, 106.0, 102.0, 98.0, 95.0, 92.0, 90.0, 88.0, 86.0, 83.0,
    81.0, 79.0, 76.0, 74.0, 72.0, 71.0, 69.0, 67.0, 65.0, 63.0, 62.0, 60.0, 58.0, 56.0, 54.0, 52.0,
    51.0, 50.0, 48.0, 47.0, 45.0, 43.0, 41.0, 38.0, 36.0, 33.0, 31.0, 29.0, 27.0, 25.0, 24.0, 23.0,
    22.0, 21.0, 20.0, 19.0, 18.0, 17.0, 16.0, 16.0, 15.0, 14.0, 13.0, 12.0, 11.0, 10.0, 8.0, 7.0,
    6.0, 4.0, 3.0, 3.0, 2.0, 2.0,
];

/// The Wind Erosion Equation's soil erodibility `I`, tons per acre a year, for the percent of
/// dry soil fractions over 0.84 mm, read between the rows of Woodruff and Siddoway's (1965)
/// Table 1 (their example: 25 percent is 86). Under 1 percent reads as 1, over 80 as 80.
pub fn weq_erodibility(percent_over_084: f64) -> f64 {
    let x = percent_over_084.clamp(1.0, 80.0);
    let below = x.floor();
    let i = below as usize;
    if i >= 80 {
        ERODIBILITY[80]
    } else {
        ERODIBILITY[i] + (x - below) * (ERODIBILITY[i + 1] - ERODIBILITY[i])
    }
}

/// The gamma function for `x >= 0.5` (the Lanczos approximation with g = 7 and nine
/// coefficients), as the ecology library's `erosion-gamma`.
pub fn gamma(x: f64) -> f64 {
    const C: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        0.000_009_984_369_578_019_572,
        0.000_000_150_563_273_514_931_16,
    ];
    let y = x - 1.0;
    let mut a = C[0];
    for (i, c) in C.iter().enumerate().skip(1) {
        a += c / (y + i as f64);
    }
    let t = y + 7.5;
    (2.0 * std::f64::consts::PI).sqrt() * raise(t, y + 0.5) * strict::exp(-t) * a
}

/// The mean of the cube of a Weibull-distributed wind of shape `k` over the cube of its mean:
/// `Γ(1 + 3/k) / Γ(1 + 1/k)³`.
pub fn weibull_cube(k: f64) -> f64 {
    let mean = gamma(1.0 + 1.0 / k);
    gamma(1.0 + 3.0 / k) / (mean * mean * mean)
}

/// The winds of a step as multiples of its mean wind: the middles of `bins` equal-probability
/// bins of a Weibull distribution of shape `k` (at least 0.5), scaled so that the mean of their
/// cubes is the distribution's ([`weibull_cube`]), since wind erosion goes with the cube of
/// the wind. Their mean then comes out a little above 1 (1.2 percent with 20 bins and `k` =
/// 2). One bin is steady wind, `[1]`. This is the ecology library's `erosion-wind-bins`.
pub fn weibull_bins(bins: usize, k: f64) -> Vec<f64> {
    if bins <= 1 {
        return vec![1.0];
    }
    let k = if k < 0.5 { 0.5 } else { k };
    let n = bins as f64;
    let quantiles: Vec<f64> = (0..bins)
        .map(|i| raise(-strict::log(1.0 - (i as f64 + 0.5) / n), 1.0 / k))
        .collect();
    let mut sum = 0.0;
    for q in &quantiles {
        sum += q;
    }
    let mean = sum / n;
    let unit_bins: Vec<f64> = quantiles.iter().map(|q| q / mean).collect();
    let mut cubes = 0.0;
    for u in &unit_bins {
        cubes += u * u * u;
    }
    let scale = raise(weibull_cube(k) / (cubes / n), 1.0 / 3.0);
    unit_bins.iter().map(|u| u * scale).collect()
}

// ---- The rose ---------------------------------------------------------------------------------

/// A wind rose: the share of a step's wind that blows **from** each of the eight headings 0,
/// 45, ..., 315 (NetLogo headings: 0 is north, clockwise).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rose(pub [f64; 8]);

impl Rose {
    /// The rose of a wind from one direction (degrees, any number): split between the two
    /// headings beside it by the share of the angle, so 10 degrees is 7/9 from heading 0 and
    /// 2/9 from heading 45. An approximation: the rose's mean direction is within half a degree
    /// of the direction given.
    pub fn from_direction(degrees: f64) -> Rose {
        let mut shares = [0.0; 8];
        add_direction(&mut shares, degrees, 1.0);
        Rose(shares)
    }

    /// `landscape:wind-rose-from`: the rose of a list of wind directions (degrees), each
    /// counting the same and split as [`Rose::from_direction`] splits it. An empty list or a
    /// direction that is not a number is refused.
    pub fn from_directions(directions: &[f64]) -> Result<Rose, Error> {
        if directions.is_empty() {
            return Err(Error::Argument(
                "a wind rose needs at least one wind direction".into(),
            ));
        }
        if let Some(bad) = directions.iter().find(|d| !d.is_finite()) {
            return Err(Error::Argument(format!(
                "a wind direction must be a number of degrees, not {bad}"
            )));
        }
        let mut shares = [0.0; 8];
        let weight = 1.0 / directions.len() as f64;
        for &direction in directions {
            add_direction(&mut shares, direction, weight);
        }
        // The shares are sums of many rounded parts: bring their total to exactly 1.
        let mut total = 0.0;
        for share in &shares {
            total += share;
        }
        for share in &mut shares {
            *share /= total;
        }
        Ok(Rose(shares))
    }

    /// The direction the rose's wind comes from on average (degrees, 0 to 360): the direction
    /// of the sum of its eight headings, each as long as its share. `None` where they cancel.
    pub fn mean_direction(&self) -> Option<f64> {
        let (mut east, mut north) = (0.0, 0.0);
        for (k, share) in self.0.iter().enumerate() {
            let radians = strict::to_radians(HEADINGS[k]);
            east += share * strict::sin(radians);
            north += share * strict::cos(radians);
        }
        if east.abs() < 1e-12 && north.abs() < 1e-12 {
            return None;
        }
        let degrees = strict::to_degrees(strict::atan2(east, north));
        Some(if degrees < 0.0 {
            degrees + 360.0
        } else {
            degrees
        })
    }
}

/// Adds `weight` of wind from `degrees` to the two headings beside it.
fn add_direction(shares: &mut [f64; 8], degrees: f64, weight: f64) {
    let turned = degrees % 360.0;
    let turned = if turned < 0.0 { turned + 360.0 } else { turned };
    let sector = (turned / 45.0).floor();
    let part = turned / 45.0 - sector;
    let k = (sector as usize) % 8;
    shares[k] += weight * (1.0 - part);
    shares[(k + 1) % 8] += weight * part;
}

// ---- Inputs -----------------------------------------------------------------------------------

/// The method of [`step`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Law {
    /// RWEQ carried along the wind (the module's description). The default.
    Rweq,
    /// The Wind Erosion Equation's `E3 = I × K' × C / 100` with Chepil's climatic factor, for
    /// each cell by itself: no transport between cells and no deposit. A check on the first.
    /// It takes the surface's `erodibility_index`, `ridge_factor`, `cover` (the loss counts
    /// for the bare share of the ground), `snow`, `shelter` and `barriers`, the soil
    /// `available` and the `fine_share`; RWEQ's soil, roughness, residue and wetness inputs
    /// play no part in it.
    ChepilWeq,
}

impl Law {
    /// The law a model names: `"rweq"` or `"chepil-weq"`.
    pub fn from_name(name: &str) -> Result<Law, Error> {
        match name {
            "rweq" => Ok(Law::Rweq),
            "chepil-weq" => Ok(Law::ChepilWeq),
            other => Err(Error::Argument(format!(
                "the wind erosion law is \"rweq\" or \"chepil-weq\", not \"{other}\""
            ))),
        }
    }
}

/// What the wind brings across an upwind edge of the world (and across the edge of a cell
/// without data, which counts as outside the world).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edge {
    /// Nothing comes in. Soil carried to a downwind edge leaves either way. The default.
    Open,
    /// The first cell receives what the wind would carry after crossing `fetch` meters of
    /// ground like that cell's own: a plowed margin outside the world.
    Supply { fetch: f64 },
}

/// The wind and weather of a step.
#[derive(Clone, Copy, Debug)]
pub struct Weather<'a> {
    /// The mean wind at 10 m over the step, m/s: a number, or a value per cell (a local wind
    /// field). A cell with no wind value is a cell without data.
    pub speed: Field<'a>,
    /// The share of the step's wind from each heading 0, 45, ..., 315. Sums to 1 within 1e-9.
    pub rose: [f64; 8],
    /// How many equal-probability bins the step's wind speeds are taken in; 1 is steady wind.
    pub bins: usize,
    /// The shape `k` of the Weibull distribution of the step's wind speeds (lower is gustier).
    /// Under 0.5 is taken as 0.5.
    pub weibull_k: f64,
    /// The length of the step in days.
    pub days: f64,
    /// The step's rain, mm, and its days with rain, for RWEQ's soil wetness.
    pub rain: f64,
    pub rain_days: f64,
    /// The step's mean temperature, °C.
    pub temperature: f64,
    /// The mean solar radiation, MJ/m² a day.
    pub solar: f64,
    /// The roughness length that brings the 10 m wind to 2 m, m: a number or a value per cell.
    pub roughness_length: Field<'a>,
    /// The threshold wind at 2 m, m/s.
    pub threshold: f64,
    /// The density of air, kg/m³.
    pub air_density: f64,
    /// Thornthwaite's annual precipitation-evaporation index, for [`Law::ChepilWeq`] only
    /// ([`thornthwaite_pe`]).
    pub pe_index: Option<f64>,
    /// For a local wind field: what the wind from each heading is multiplied by at each cell
    /// (a missing value is 1). `None` is 1 everywhere.
    pub heading_factor: Option<[Field<'a>; 8]>,
    /// The coefficient of the potential evapotranspiration in the soil wetness:
    /// [`ETP_COEFFICIENT`], the paper's as printed, which may be a misprint for ten times as
    /// much.
    pub evaporation_coefficient: f64,
}

impl<'a> Weather<'a> {
    /// A step of `days` days with mean wind `speed` and the rose `rose`, steady (one bin), with
    /// no rain, 15 °C, 20 MJ/m² a day of sun, a roughness length of 1 mm, RWEQ's threshold and
    /// standard air.
    pub fn new(speed: impl Into<Field<'a>>, rose: [f64; 8], days: f64) -> Weather<'a> {
        Weather {
            speed: speed.into(),
            rose,
            bins: 1,
            weibull_k: 2.0,
            days,
            rain: 0.0,
            rain_days: 0.0,
            temperature: 15.0,
            solar: 20.0,
            roughness_length: Field::Even(0.001),
            threshold: THRESHOLD_2M,
            air_density: AIR_DENSITY,
            pe_index: None,
            heading_factor: None,
            evaporation_coefficient: ETP_COEFFICIENT,
        }
    }
}

/// How a barrier's shelter falls off downwind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BarrierLaw {
    /// [`shelter_cut`]: the share `max_cut` of the wind taken beside the barrier, falling in a
    /// straight line to nothing at `reach` barrier heights. The Dust Bowl model's rule.
    Linear { max_cut: f64, reach: f64 },
    /// [`barrier_wind`]: RWEQ's equation for a barrier of this optical density, percent.
    OpticalDensity { percent: f64 },
}

impl BarrierLaw {
    /// The share of the wind cut at `distance` barrier heights downwind.
    pub fn cut(&self, distance: f64) -> f64 {
        match *self {
            BarrierLaw::Linear { max_cut, reach } => shelter_cut(distance, max_cut, reach),
            BarrierLaw::OpticalDensity { percent } => 1.0 - barrier_wind(percent, distance),
        }
    }

    fn check(&self) -> Result<(), Error> {
        match *self {
            BarrierLaw::Linear { max_cut, reach } => {
                check_number("a barrier's largest cut of the wind", max_cut)?;
                check_number("a barrier's reach", reach)
            }
            BarrierLaw::OpticalDensity { percent } => {
                check_number("a barrier's optical density", percent)
            }
        }
    }
}

/// Barriers to the wind (shelterbelts, hedges), for [`barrier_shelter`].
#[derive(Clone, Copy, Debug)]
pub struct Barriers<'a> {
    /// The height of the barrier in each cell, m; 0 or a missing value is no barrier. The
    /// barrier stands across the middle of its cell.
    pub height: Field<'a>,
    pub law: BarrierLaw,
}

/// The ground of a step. Each field is a number for the whole world or a value per cell.
/// Percents are 0 to 100, shares 0 to 1; a value over its range is taken as the top of it.
#[derive(Clone, Copy, Debug)]
pub struct Surface<'a> {
    /// Sand, silt and clay of the surface layer, percent by weight. A cell where one of them is
    /// missing is a cell without data (unless `erodible` is given).
    pub sand: Field<'a>,
    pub silt: Field<'a>,
    pub clay: Field<'a>,
    /// Organic matter and calcium carbonate, percent; a missing value is 0.
    pub organic_matter: Field<'a>,
    pub caco3: Field<'a>,
    /// The erodible fraction `EF`, 0 to 1, in place of the one worked out from the five fields
    /// above. Where it is given, a cell where it is missing is a cell without data.
    pub erodible: Option<Field<'a>>,
    /// The soil crust factor `SCF`, in place of the one from clay and organic matter. A missing
    /// value falls back on that one.
    pub crust: Option<Field<'a>>,
    /// The soil that can be lifted in this step, kg/m²: a cell can't lose more. `None`, or a
    /// missing value, is no limit. Soil laid down in the step can be lifted again.
    pub available: Option<Field<'a>>,
    /// Bulk density, kg/m³, for the `change` output.
    pub density: Option<Field<'a>>,
    /// The share of what the wind lifts that goes into suspension at once, 0 to 1.
    pub fine_share: Field<'a>,
    /// Canopy cover of a growing crop or grass, 0 to 1.
    pub cover: Field<'a>,
    /// Flat residue: the percent of the ground it covers.
    pub residue_cover: Field<'a>,
    /// Standing residue: its silhouette area, cm² per m².
    pub silhouette: Field<'a>,
    /// Tillage ridges: height and spacing, cm. A spacing of 0 is no ridges.
    pub ridge_height: Field<'a>,
    pub ridge_spacing: Field<'a>,
    /// The angle of the wind to the ridges, degrees: 0 is straight across them. Used for every
    /// heading unless `ridge_heading` is given.
    pub ridge_angle: Field<'a>,
    /// The heading the ridges run along, degrees. Where given, each heading's wind takes its
    /// own angle to the ridges from it.
    pub ridge_heading: Option<Field<'a>>,
    /// Random roughness of clods, `Crr`.
    pub random_roughness: Field<'a>,
    /// RWEQ's soil wetness factor `SW`, 1 on dry soil and 0 on soil too wet to blow, in place
    /// of the one worked out from the weather. A missing value falls back on that one.
    pub wetness: Option<Field<'a>>,
    /// The share of the cell under snow, 0 to 1: a cell under snow doesn't erode.
    pub snow: Field<'a>,
    /// The share by which the wind at the cell is cut, 0 to 1, for every heading.
    pub shelter: Field<'a>,
    /// Barriers, whose shelter along each heading is worked out and combined with `shelter`
    /// (the winds left by the two are multiplied).
    pub barriers: Option<Barriers<'a>>,
    /// For [`Law::ChepilWeq`]: the soil erodibility `I`, tons per acre a year (a soil survey's
    /// wind erodibility index, or [`weq_erodibility`]). A cell where it is missing is a cell
    /// without data under that law.
    pub erodibility_index: Option<Field<'a>>,
    /// For [`Law::ChepilWeq`]: the Wind Erosion Equation's ridge roughness factor, 1 for a
    /// smooth field. `None` is 1.
    pub ridge_factor: Option<Field<'a>>,
}

impl<'a> Surface<'a> {
    /// Bare, smooth, dry-weather ground of the given texture: no organic matter or carbonate,
    /// no cover, residue, ridges, snow or shelter, no limit on the soil, nothing suspended.
    pub fn bare(
        sand: impl Into<Field<'a>>,
        silt: impl Into<Field<'a>>,
        clay: impl Into<Field<'a>>,
    ) -> Surface<'a> {
        Surface {
            sand: sand.into(),
            silt: silt.into(),
            clay: clay.into(),
            organic_matter: Field::Even(0.0),
            caco3: Field::Even(0.0),
            erodible: None,
            crust: None,
            available: None,
            density: None,
            fine_share: Field::Even(0.0),
            cover: Field::Even(0.0),
            residue_cover: Field::Even(0.0),
            silhouette: Field::Even(0.0),
            ridge_height: Field::Even(0.0),
            ridge_spacing: Field::Even(0.0),
            ridge_angle: Field::Even(0.0),
            ridge_heading: None,
            random_roughness: Field::Even(0.0),
            wetness: None,
            snow: Field::Even(0.0),
            shelter: Field::Even(0.0),
            barriers: None,
            erodibility_index: None,
            ridge_factor: None,
        }
    }
}

/// The settings of [`step`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub law: Law,
    pub edge: Edge,
    /// The longest period RWEQ's factors are worked out for, days: a longer step is split into
    /// equal periods no longer than this, each with the step's weather spread evenly.
    pub period_days: f64,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            law: Law::Rweq,
            edge: Edge::Open,
            period_days: PERIOD_DAYS,
        }
    }
}

/// Where [`step`] writes its per-cell results; each is optional. A cell without data gets the
/// NODATA value.
#[derive(Debug, Default)]
pub struct Outputs<'a> {
    /// Soil taken from the cell, kg/m².
    pub loss: Option<&'a mut [f64]>,
    /// Soil laid down in the cell, kg/m².
    pub deposit: Option<&'a mut [f64]>,
    /// Of the loss, what went into suspension, kg/m²: a host's dust clouds take it.
    pub dust: Option<&'a mut [f64]>,
    /// The transport leaving the cell, kg per meter of width, each heading by its share: a
    /// diagnostic.
    pub transport: Option<&'a mut [f64]>,
    /// The change in the soil's depth, m: deposit less loss, over the density. NODATA where the
    /// surface has no density for the cell.
    pub change: Option<&'a mut [f64]>,
}

/// What a step of wind moved, in kilograms.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Balance {
    /// Transport that came in across an upwind edge (0 on an open edge).
    pub entered: f64,
    /// Soil taken from cells: what joined the transport and what went into suspension.
    pub eroded: f64,
    /// Of `eroded`, what went into suspension at once (the cells' `dust`).
    pub suspended: f64,
    /// Soil laid down in cells.
    pub deposited: f64,
    /// Transport that left across a downwind edge. Under [`Law::ChepilWeq`], which carries
    /// nothing from cell to cell, everything eroded and not suspended.
    pub left: f64,
    /// Loss the wind wanted but the cell had no soil to give (the `available` limit). Outside
    /// the balance: it never left a cell.
    pub capped: f64,
    /// Days of the step with no wind above the threshold at the windiest cell, before shelter
    /// and before any factor for a heading.
    pub calm_days: f64,
}

impl Balance {
    /// `entered + eroded - suspended - deposited - left`: zero up to rounding. Every kilogram
    /// taken from a cell is laid down in another, carried out of the world or lifted into
    /// suspension.
    pub fn residual(&self) -> f64 {
        self.entered + self.eroded - self.suspended - self.deposited - self.left
    }

    /// The same as the water erosion's [`Moved`], in kilograms rather than cubic meters:
    /// `exported` is what the world lost, `eroded - deposited`. Its other terms are 0: the
    /// wind's supply limit lowers the transport itself, so what it held back (`capped` here)
    /// is no part of that balance.
    pub fn moved(&self) -> Moved {
        Moved {
            eroded: self.eroded,
            deposited: self.deposited,
            exported: self.eroded - self.deposited,
            ..Moved::default()
        }
    }

    /// What `landscape:last-wind` reports after a `landscape:wind-step`: entered, eroded, suspended, deposited, left and
    /// capped, in kg.
    pub fn report(&self) -> [f64; 6] {
        [
            self.entered,
            self.eroded,
            self.suspended,
            self.deposited,
            self.left,
            self.capped,
        ]
    }
}

impl std::ops::AddAssign for Balance {
    /// A running account over steps: each term added.
    fn add_assign(&mut self, other: Balance) {
        self.entered += other.entered;
        self.eroded += other.eroded;
        self.suspended += other.suspended;
        self.deposited += other.deposited;
        self.left += other.left;
        self.capped += other.capped;
        self.calm_days += other.calm_days;
    }
}

// ---- Lines of cells along the wind ------------------------------------------------------------

/// Checks that `heading` is one of the eight (0 to 7, for 0, 45, ..., 315 degrees).
pub(crate) fn check_heading(heading: usize) -> Result<(), Error> {
    if heading < 8 {
        Ok(())
    } else {
        Err(Error::Argument(format!(
            "a wind heading is numbered 0 to 7 (for 0, 45, ..., 315 degrees), not {heading}"
        )))
    }
}

/// Refuses a world in which the wind from `heading` never meets an edge: every direction it
/// moves in wraps.
pub(crate) fn check_not_endless(grid: &Grid, heading: usize) -> Result<(), Error> {
    let (dc, dr) = NEIGHBORS[heading];
    if (dc == 0 || grid.wrap_x) && (dr == 0 || grid.wrap_y) {
        return Err(Error::Argument(format!(
            "the wind from heading {} would blow round and round this world, which wraps that \
             way, and never meet an edge: wind erosion needs a world that doesn't wrap along \
             the wind",
            HEADINGS[heading]
        )));
    }
    Ok(())
}

/// Calls `visit` with each line of cells the wind from `heading` blows along, from its most
/// upwind cell to its most downwind one. A line starts at a cell inside the world whose upwind
/// neighbor is past an edge or outside the world, and ends where its downwind neighbor is. The
/// lines come in the order of their first cells' numbers, and every cell inside the world is in
/// exactly one of them.
pub(crate) fn for_each_line(
    grid: &Grid,
    heading: usize,
    inside: &[bool],
    mut visit: impl FnMut(&[usize]),
) {
    let downwind = (heading + 4) % 8;
    let mut line = Vec::new();
    for start in 0..grid.len() {
        if !inside[start] {
            continue;
        }
        if grid.neighbor(start, heading).is_some_and(|up| inside[up]) {
            continue;
        }
        line.clear();
        let mut cell = start;
        loop {
            line.push(cell);
            match grid.neighbor(cell, downwind) {
                Some(next) if inside[next] && next != start => cell = next,
                _ => break,
            }
        }
        visit(&line);
    }
}

// ---- The sweep --------------------------------------------------------------------------------

/// The per-cell sums of a step.
struct Tally {
    loss: Vec<f64>,
    deposit: Vec<f64>,
    dust: Vec<f64>,
    transport: Vec<f64>,
}

impl Tally {
    fn new(len: usize) -> Tally {
        Tally {
            loss: vec![0.0; len],
            deposit: vec![0.0; len],
            dust: vec![0.0; len],
            transport: vec![0.0; len],
        }
    }

    /// Writes the sums out, NODATA at the cells outside the world.
    fn write(&self, grid: &Grid, inside: &[bool], density: Option<Field>, outputs: Outputs) {
        let Outputs {
            loss,
            deposit,
            dust,
            transport,
            change,
        } = outputs;
        for (out, values) in [
            (loss, &self.loss),
            (deposit, &self.deposit),
            (dust, &self.dust),
            (transport, &self.transport),
        ] {
            if let Some(out) = out {
                for cell in 0..grid.len() {
                    out[cell] = if inside[cell] {
                        values[cell]
                    } else {
                        grid.nodata
                    };
                }
            }
        }
        if let Some(out) = change {
            for cell in 0..grid.len() {
                let rho = match density {
                    Some(field) if !field.is_missing_at(grid, cell) => field.at(grid, cell),
                    _ => 0.0,
                };
                out[cell] = if inside[cell] && rho > 0.0 {
                    (self.deposit[cell] - self.loss[cell]) / rho
                } else {
                    grid.nodata
                };
            }
        }
    }
}

/// One sweep: the wind from `heading` over ground of transport capacity `qmax` and critical
/// length `s`, counting by `share`. `available` is what each cell can still lose, kg/m²
/// (infinite for no limit), and is brought up to date.
#[allow(clippy::too_many_arguments)]
fn sweep(
    grid: &Grid,
    heading: usize,
    share: f64,
    qmax: &[f64],
    s: &[f64],
    inside: &[bool],
    fine_share: Field,
    edge: Edge,
    mut available: Option<&mut [f64]>,
    tally: &mut Tally,
    balance: &mut Balance,
) {
    let length = grid.step_length(heading);
    let area = grid.cell_size() * grid.cell_size();
    let width = area / length;
    for_each_line(grid, heading, inside, |line| {
        let first = line[0];
        let mut q = match edge {
            Edge::Open => 0.0,
            Edge::Supply { fetch } => transport_at(qmax[first], s[first], fetch),
        };
        balance.entered += share * q * width;
        for &cell in line {
            let capacity = qmax[cell];
            if q >= capacity {
                // More arrives than the wind can carry here: the excess is laid down.
                let excess = q - capacity;
                if excess > 0.0 {
                    let laid = share * excess / length;
                    tally.deposit[cell] += laid;
                    balance.deposited += share * excess * width;
                    if let Some(available) = available.as_deref_mut() {
                        available[cell] += laid;
                    }
                }
                q = capacity;
            } else {
                // The wind picks up: along this cell's own curve from where it carries `q`.
                let reach = s[cell] * (-strict::log(1.0 - q / capacity)).sqrt();
                let carried = transport_at(capacity, s[cell], reach + length);
                let mut lifted = if carried > q { carried - q } else { 0.0 };
                let mut loss = share * lifted / length;
                if let Some(available) = available.as_deref_mut() {
                    let there = available[cell];
                    if there < loss {
                        balance.capped += (loss - there) * area;
                        lifted = if loss > 0.0 {
                            lifted * (there / loss)
                        } else {
                            0.0
                        };
                        loss = there;
                        available[cell] = 0.0;
                    } else {
                        available[cell] = there - loss;
                    }
                }
                let fine = unit(fine_share.at(grid, cell));
                tally.loss[cell] += loss;
                tally.dust[cell] += fine * loss;
                balance.eroded += share * lifted * width;
                balance.suspended += fine * (share * lifted * width);
                q += (1.0 - fine) * lifted;
            }
            tally.transport[cell] += share * q;
        }
        balance.left += share * q * width;
    });
}

/// The chained sweep by itself, for a wind from one heading (0 to 7, for 0, 45, ..., 315
/// degrees) over ground whose transport capacity `qmax` (kg/m) and critical length `s` (m) are
/// given per cell: the module's description, steps 1 and 2, with nothing suspended and no limit
/// on the soil. A cell where either is missing is outside the world. The outputs are written
/// for this heading alone.
pub fn transport_step(
    grid: &Grid,
    heading: usize,
    qmax: &[f64],
    s: &[f64],
    edge: Edge,
    outputs: Outputs,
) -> Result<Balance, Error> {
    check_heading(heading)?;
    grid.check("the transport capacity", qmax)?;
    grid.check("the critical length", s)?;
    check_outputs(grid, &outputs)?;
    check_edge(edge)?;
    check_not_endless(grid, heading)?;
    let inside: Vec<bool> = (0..grid.len())
        .map(|cell| !grid.is_missing(qmax[cell]) && !grid.is_missing(s[cell]))
        .collect();
    for cell in 0..grid.len() {
        if inside[cell] && (qmax[cell] < 0.0 || (qmax[cell] > 0.0 && s[cell] <= 0.0)) {
            return Err(Error::Argument(format!(
                "a transport capacity must be 0 or more, with a critical length above 0 where \
                 it is more: patch number {cell} has {} and {}",
                qmax[cell], s[cell]
            )));
        }
    }
    let mut tally = Tally::new(grid.len());
    let mut balance = Balance::default();
    sweep(
        grid,
        heading,
        1.0,
        qmax,
        s,
        &inside,
        Field::Even(0.0),
        edge,
        None,
        &mut tally,
        &mut balance,
    );
    tally.write(grid, &inside, None, outputs);
    Ok(balance)
}

// ---- Shelter ----------------------------------------------------------------------------------

/// The shelter barriers give each cell from a wind from `heading` (0 to 7): `out` receives the
/// share of the wind cut, 0 to 1. For each barrier upwind of a cell on its line (and the one in
/// the cell itself), the cut of the barrier's law is averaged over the cell's length along the
/// wind, in 8 equal parts, each at its distance from the barrier in the barrier's own heights;
/// the part of a barrier's own cell upwind of it is not sheltered. A cell takes the largest of
/// its barriers' cuts. Averaging over the cell is what lets a cell longer than a barrier's
/// reach still feel it; it is this module's choice, not a published rule.
///
/// A barrier is taken to stand across the wind that meets it, except a row seen end-on: a
/// barrier cell with a barrier before or after it along the wind and none on either side
/// across it is a row running with the wind, and gives no shelter. (A belt several cells
/// deep has barriers at its sides too, and counts.) This also is the module's rule.
pub fn barrier_shelter(
    grid: &Grid,
    barriers: &Barriers,
    heading: usize,
    out: &mut [f64],
) -> Result<(), Error> {
    check_heading(heading)?;
    grid.check("the shelter", out)?;
    barriers.height.check(grid, "the barrier height")?;
    barriers.law.check()?;
    check_not_endless(grid, heading)?;
    let everywhere = vec![true; grid.len()];
    let length = grid.step_length(heading);
    let parts = SHELTER_PARTS as f64;
    let mut seen: Vec<(f64, f64)> = Vec::new();
    let stands = |cell: usize, k: usize| {
        grid.neighbor(cell, k)
            .is_some_and(|next| barriers.height.at(grid, next) > 0.0)
    };
    // A row running with the wind: barriers along it, none beside it.
    let end_on = |cell: usize| {
        (stands(cell, heading) || stands(cell, (heading + 4) % 8))
            && !stands(cell, (heading + 2) % 8)
            && !stands(cell, (heading + 6) % 8)
    };
    for_each_line(grid, heading, &everywhere, |line| {
        seen.clear();
        for (n, &cell) in line.iter().enumerate() {
            let at = n as f64 * length;
            let height = barriers.height.at(grid, cell);
            if height > 0.0 && !end_on(cell) {
                seen.push((at, height));
            }
            let mut cut = 0.0;
            for &(from, height) in &seen {
                let mut sum = 0.0;
                for part in 0..SHELTER_PARTS {
                    let place = at + length * ((part as f64 + 0.5) / parts - 0.5);
                    if place >= from {
                        sum += barriers.law.cut((place - from) / height);
                    }
                }
                let here = sum / parts;
                if here > cut {
                    cut = here;
                }
            }
            out[cell] = cut;
        }
    });
    Ok(())
}

// ---- The step ---------------------------------------------------------------------------------

fn check_outputs(grid: &Grid, outputs: &Outputs) -> Result<(), Error> {
    for (what, out) in [
        ("the loss", &outputs.loss),
        ("the deposit", &outputs.deposit),
        ("the dust", &outputs.dust),
        ("the transport", &outputs.transport),
        ("the change", &outputs.change),
    ] {
        if let Some(out) = out {
            grid.check(what, out)?;
        }
    }
    Ok(())
}

fn check_edge(edge: Edge) -> Result<(), Error> {
    if let Edge::Supply { fetch } = edge
        && !(fetch.is_finite() && fetch >= 0.0)
    {
        return Err(Error::Argument(format!(
            "the fetch of the edge's supply must be 0 or more meters, not {fetch}"
        )));
    }
    Ok(())
}

fn check_number(what: &str, value: f64) -> Result<(), Error> {
    if value.is_finite() && value >= 0.0 {
        Ok(())
    } else {
        Err(Error::Argument(format!(
            "{what} must be 0 or more, not {value}"
        )))
    }
}

/// Checks every input of a step.
fn check(
    grid: &Grid,
    surface: &Surface,
    weather: &Weather,
    options: &Options,
) -> Result<(), Error> {
    weather.speed.check(grid, "the wind speed")?;
    weather
        .roughness_length
        .check(grid, "the roughness length")?;
    let mut total = 0.0;
    for (k, &share) in weather.rose.iter().enumerate() {
        if !(share.is_finite() && share >= 0.0) {
            return Err(Error::Argument(format!(
                "a share of the wind rose must be 0 or more: heading {} has {share}",
                HEADINGS[k]
            )));
        }
        total += share;
    }
    if (total - 1.0).abs() > 1e-9 {
        return Err(Error::Argument(format!(
            "the eight shares of the wind rose must sum to 1, not {total}"
        )));
    }
    if weather.bins == 0 || weather.bins > MOST_BINS {
        return Err(Error::Argument(format!(
            "the wind's speeds are taken in 1 to {MOST_BINS} bins, not {}",
            weather.bins
        )));
    }
    if !(weather.weibull_k.is_finite() && weather.weibull_k > 0.0) {
        return Err(Error::Argument(format!(
            "the Weibull shape of the wind must be more than 0, not {}",
            weather.weibull_k
        )));
    }
    check_number("the step's length in days", weather.days)?;
    check_number("the rain", weather.rain)?;
    check_number("the days with rain", weather.rain_days)?;
    check_number("the solar radiation", weather.solar)?;
    check_number("the threshold wind", weather.threshold)?;
    check_number("the density of air", weather.air_density)?;
    check_number(
        "the coefficient of the evapotranspiration",
        weather.evaporation_coefficient,
    )?;
    if !weather.temperature.is_finite() {
        return Err(Error::Argument(format!(
            "the temperature must be a number, not {}",
            weather.temperature
        )));
    }
    if let Some(factors) = &weather.heading_factor {
        for factor in factors {
            factor.check(grid, "the wind's factor for a heading")?;
        }
    }
    if !(options.period_days.is_finite() && options.period_days > 0.0) {
        return Err(Error::Argument(format!(
            "the longest period must be more than 0 days, not {}",
            options.period_days
        )));
    }
    check_edge(options.edge)?;
    for (what, field) in [
        ("the sand", Some(surface.sand)),
        ("the silt", Some(surface.silt)),
        ("the clay", Some(surface.clay)),
        ("the organic matter", Some(surface.organic_matter)),
        ("the calcium carbonate", Some(surface.caco3)),
        ("the erodible fraction", surface.erodible),
        ("the soil crust factor", surface.crust),
        ("the soil available", surface.available),
        ("the bulk density", surface.density),
        ("the fine share", Some(surface.fine_share)),
        ("the cover", Some(surface.cover)),
        ("the flat residue cover", Some(surface.residue_cover)),
        ("the silhouette area", Some(surface.silhouette)),
        ("the ridge height", Some(surface.ridge_height)),
        ("the ridge spacing", Some(surface.ridge_spacing)),
        ("the ridge angle", Some(surface.ridge_angle)),
        ("the random roughness", Some(surface.random_roughness)),
        ("the soil wetness factor", surface.wetness),
        ("the snow cover", Some(surface.snow)),
        ("the shelter", Some(surface.shelter)),
        ("the erodibility index", surface.erodibility_index),
        ("the ridge roughness factor", surface.ridge_factor),
    ] {
        if let Some(field) = field {
            field.check(grid, what)?;
        }
    }
    match surface.ridge_heading {
        Some(Field::Varied(values)) => grid.check("the ridge heading", values)?,
        Some(Field::Even(value)) if !value.is_finite() => {
            return Err(Error::Argument(format!(
                "the ridge heading must be a number of degrees, not {value}"
            )));
        }
        _ => {}
    }
    if weather.days / options.period_days > MOST_PERIODS {
        return Err(Error::Argument(format!(
            "a step of {} days in periods of {} days is more than {MOST_PERIODS} periods",
            weather.days, options.period_days
        )));
    }
    if let Some(barriers) = &surface.barriers {
        barriers.height.check(grid, "the barrier height")?;
        barriers.law.check()?;
    }
    if options.law == Law::ChepilWeq {
        if surface.erodibility_index.is_none() {
            return Err(Error::Argument(
                "the Chepil law needs the soil's erodibility index (tons per acre a year)".into(),
            ));
        }
        match weather.pe_index {
            Some(pe) if pe.is_finite() && pe > 0.0 => {}
            _ => {
                return Err(Error::Argument(
                    "the Chepil law needs Thornthwaite's annual precipitation-evaporation \
                     index, a number above 0"
                        .into(),
                ));
            }
        }
    }
    Ok(())
}

/// Which cells are inside the world: those whose soil and wind are known.
fn inside_mask(grid: &Grid, surface: &Surface, weather: &Weather, law: Law) -> Vec<bool> {
    (0..grid.len())
        .map(|cell| {
            let soil = match (law, surface.erodible) {
                (Law::ChepilWeq, _) => surface
                    .erodibility_index
                    .is_some_and(|index| !index.is_missing_at(grid, cell)),
                (Law::Rweq, Some(erodible)) => !erodible.is_missing_at(grid, cell),
                (Law::Rweq, None) => {
                    !surface.sand.is_missing_at(grid, cell)
                        && !surface.silt.is_missing_at(grid, cell)
                        && !surface.clay.is_missing_at(grid, cell)
                }
            };
            soil && !weather.speed.is_missing_at(grid, cell)
        })
        .collect()
}

/// The step's periods: how many, and the days in each.
fn periods(weather: &Weather, options: &Options) -> (usize, f64) {
    let count = (weather.days / options.period_days).ceil();
    let count = if count < 1.0 { 1.0 } else { count };
    (count as usize, weather.days / count)
}

/// The shelter of each cell from the wind from `heading`: the surface's `shelter` and its
/// barriers' together.
fn shelter_for(grid: &Grid, surface: &Surface, heading: usize) -> Result<Vec<f64>, Error> {
    let mut cut: Vec<f64> = (0..grid.len())
        .map(|cell| unit(surface.shelter.at(grid, cell)))
        .collect();
    if let Some(barriers) = &surface.barriers {
        let mut behind = vec![0.0; grid.len()];
        barrier_shelter(grid, barriers, heading, &mut behind)?;
        for cell in 0..grid.len() {
            cut[cell] = 1.0 - (1.0 - cut[cell]) * (1.0 - behind[cell]);
        }
    }
    Ok(cut)
}

/// The mean wind at 10 m at `cell` for the wind from `heading`, after the heading's factor and
/// the shelter `cut`.
fn wind_at(grid: &Grid, weather: &Weather, heading: usize, cell: usize, cut: f64) -> f64 {
    let factor = match &weather.heading_factor {
        Some(factors) if !factors[heading].is_missing_at(grid, cell) => {
            factors[heading].at(grid, cell)
        }
        _ => 1.0,
    };
    weather.speed.at(grid, cell) * factor * (1.0 - cut)
}

/// The angle of the wind from `heading` to the ridges at `cell`, degrees, 0 being across them.
fn ridge_angle(grid: &Grid, surface: &Surface, heading: usize, cell: usize) -> f64 {
    match surface.ridge_heading {
        Some(along) if !along.is_missing_at(grid, cell) => {
            let along = match along {
                Field::Even(value) => value,
                Field::Varied(values) => values[cell],
            };
            // The angle between the wind and the line of the ridges, 0 to 90.
            let apart = (HEADINGS[heading] - along).abs() % 180.0;
            let between = if apart > 90.0 { 180.0 - apart } else { apart };
            90.0 - between
        }
        _ => surface.ridge_angle.at(grid, cell),
    }
}

/// RWEQ's factors' product `x` at each cell inside the world for one period of `days` days of
/// wind from `heading`, and 0 outside.
fn rweq_x(
    grid: &Grid,
    surface: &Surface,
    weather: &Weather,
    inside: &[bool],
    bins: &[f64],
    days: f64,
    heading: usize,
) -> Result<Vec<f64>, Error> {
    let cut = shelter_for(grid, surface, heading)?;
    let share = if weather.days > 0.0 {
        days / weather.days
    } else {
        0.0
    };
    let from_weather = soil_wetness_with(
        weather.evaporation_coefficient,
        weather.rain * share,
        weather.rain_days * share,
        weather.temperature,
        weather.solar * days,
        days,
    );
    let count = bins.len() as f64;
    let mut x = vec![0.0; grid.len()];
    for cell in 0..grid.len() {
        if !inside[cell] {
            continue;
        }
        // The weather factor: WF = Wf (rho / g) SW SD, Wf the mean wind value times the days.
        let mean = wind_at(grid, weather, heading, cell, cut[cell]);
        let lower = to_two_meters(weather.roughness_length.at(grid, cell));
        let mut values = 0.0;
        for bin in bins {
            values += wind_value(mean * bin * lower, weather.threshold);
        }
        let wetness = match surface.wetness {
            Some(field) if !field.is_missing_at(grid, cell) => unit(field.at(grid, cell)),
            _ => from_weather,
        };
        let snow = 1.0 - unit(surface.snow.at(grid, cell));
        let wf = (values / count) * days * (weather.air_density / RWEQ_GRAVITY) * wetness * snow;
        // The soil, roughness and crop factors.
        let percent = |field: Field| field.at(grid, cell).min(100.0);
        let clay = percent(surface.clay);
        let organic = percent(surface.organic_matter);
        let ef = match surface.erodible {
            Some(field) => unit(field.at(grid, cell)),
            None => erodible_fraction(
                percent(surface.sand),
                percent(surface.silt),
                clay,
                organic,
                percent(surface.caco3),
            ),
        };
        let scf = match surface.crust {
            Some(field) if !field.is_missing_at(grid, cell) => unit(field.at(grid, cell)),
            _ => crust_factor(clay, organic),
        };
        let k = roughness_factor(
            surface.ridge_height.at(grid, cell),
            surface.ridge_spacing.at(grid, cell),
            ridge_angle(grid, surface, heading, cell),
            surface.random_roughness.at(grid, cell),
        );
        let cog = crop_factor(
            percent(surface.residue_cover),
            surface.silhouette.at(grid, cell),
            surface.cover.at(grid, cell),
        );
        x[cell] = wf * ef * scf * k * cog;
    }
    Ok(x)
}

/// `landscape:wind-factors`: each cell's transport capacity `Qmax` (kg/m) and critical field
/// length `s` (m) under [`Law::Rweq`], for one period of the step with all its wind from
/// `heading` (0 to 7, for 0, 45, ..., 315 degrees; the primitive takes the degrees), so that a
/// model can see them. A cell where
/// nothing can be carried has 0 for both; a cell without data has NODATA.
pub fn factors(
    grid: &Grid,
    surface: &Surface,
    weather: &Weather,
    options: &Options,
    heading: usize,
    qmax: &mut [f64],
    s: &mut [f64],
) -> Result<(), Error> {
    check_heading(heading)?;
    grid.check("the transport capacity", qmax)?;
    grid.check("the critical length", s)?;
    check(grid, surface, weather, options)?;
    if surface.barriers.is_some() {
        check_not_endless(grid, heading)?;
    }
    let inside = inside_mask(grid, surface, weather, Law::Rweq);
    let bins = weibull_bins(weather.bins, weather.weibull_k);
    let (_, days) = periods(weather, options);
    let x = rweq_x(grid, surface, weather, &inside, &bins, days, heading)?;
    for cell in 0..grid.len() {
        if inside[cell] {
            (qmax[cell], s[cell]) = transport_capacity(x[cell]);
        } else {
            (qmax[cell], s[cell]) = (grid.nodata, grid.nodata);
        }
    }
    Ok(())
}

/// The days of the step with no wind above the threshold: the share of the bins at or below it
/// at the windiest cell inside the world, before any shelter.
fn calm_days(grid: &Grid, weather: &Weather, inside: &[bool], bins: &[f64]) -> f64 {
    let mut strongest = 0.0;
    for (cell, &within) in inside.iter().enumerate() {
        if within {
            let at_two = weather.speed.at(grid, cell)
                * to_two_meters(weather.roughness_length.at(grid, cell));
            if at_two > strongest {
                strongest = at_two;
            }
        }
    }
    let calm = bins
        .iter()
        .filter(|&&bin| strongest * bin <= weather.threshold)
        .count();
    weather.days * calm as f64 / bins.len() as f64
}

/// `landscape:wind-step`: one step of wind over the surface (the module's description).
/// Writes the outputs asked for and gives the account of what moved, in kilograms.
///
/// A cell whose soil or wind is not known is outside the world: the wind neither picks up nor
/// lays down there, what is carried to it leaves, and its outputs are NODATA. A negative input
/// is refused, and so are a rose that doesn't sum to 1 and a world that wraps along a heading
/// the wind blows from.
pub fn step(
    grid: &Grid,
    surface: &Surface,
    weather: &Weather,
    options: &Options,
    outputs: Outputs,
) -> Result<Balance, Error> {
    check(grid, surface, weather, options)?;
    check_outputs(grid, &outputs)?;
    let len = grid.len();
    let inside = inside_mask(grid, surface, weather, options.law);
    let bins = weibull_bins(weather.bins, weather.weibull_k);
    let mut tally = Tally::new(len);
    let mut balance = Balance::default();
    let mut available: Option<Vec<f64>> = surface.available.map(|field| {
        (0..len)
            .map(|cell| {
                if field.is_missing_at(grid, cell) {
                    f64::INFINITY
                } else {
                    field.at(grid, cell)
                }
            })
            .collect()
    });
    match options.law {
        Law::Rweq => {
            let (count, days) = periods(weather, options);
            // Each heading's ground for one period; the periods are alike but for the soil
            // that is left.
            let mut ground: Vec<Option<(Vec<f64>, Vec<f64>)>> = Vec::with_capacity(8);
            for heading in 0..8 {
                if weather.rose[heading] > 0.0 && days > 0.0 {
                    check_not_endless(grid, heading)?;
                    let x = rweq_x(grid, surface, weather, &inside, &bins, days, heading)?;
                    let mut qmax = vec![0.0; len];
                    let mut s = vec![0.0; len];
                    for cell in 0..len {
                        (qmax[cell], s[cell]) = transport_capacity(x[cell]);
                    }
                    ground.push(Some((qmax, s)));
                } else {
                    ground.push(None);
                }
            }
            // Each heading's periods one after another, then the next heading's: the order of
            // the plain-NetLogo code (`landscape/nls/wind-erosion.nls` and the models that call
            // it), so that where a patch runs out of topsoil in a spell longer than 15 days the
            // winds take what it has left in the same order in both.
            for (heading, ground) in ground.iter().enumerate() {
                if let Some((qmax, s)) = ground {
                    for _ in 0..count {
                        // Each sweep's account is added to the step's as a sum of its own,
                        // as the plain-NetLogo code reports one account per sweep and adds
                        // them up, so that the account's rounding is the same.
                        let mut part = Balance::default();
                        sweep(
                            grid,
                            heading,
                            weather.rose[heading],
                            qmax,
                            s,
                            &inside,
                            surface.fine_share,
                            options.edge,
                            available.as_deref_mut(),
                            &mut tally,
                            &mut part,
                        );
                        balance.entered += part.entered;
                        balance.eroded += part.eroded;
                        balance.suspended += part.suspended;
                        balance.deposited += part.deposited;
                        balance.left += part.left;
                        balance.capped += part.capped;
                    }
                }
            }
        }
        Law::ChepilWeq => {
            let area = grid.cell_size() * grid.cell_size();
            let pe = weather.pe_index.unwrap_or(1.0);
            let index = surface.erodibility_index.unwrap_or(Field::Even(0.0));
            for heading in 0..8 {
                let share = weather.rose[heading];
                if share <= 0.0 {
                    continue;
                }
                if surface.barriers.is_some() {
                    check_not_endless(grid, heading)?;
                }
                let cut = shelter_for(grid, surface, heading)?;
                for cell in 0..len {
                    if !inside[cell] {
                        continue;
                    }
                    // E3 = I K' C / 100, tons per acre a year, for the step's share of a year
                    // on the bare share of the ground.
                    let c = climatic_factor(wind_at(grid, weather, heading, cell, cut[cell]), pe);
                    let ridges = match surface.ridge_factor {
                        Some(field) if !field.is_missing_at(grid, cell) => field.at(grid, cell),
                        _ => 1.0,
                    };
                    let bare = (1.0 - unit(surface.cover.at(grid, cell)))
                        * (1.0 - unit(surface.snow.at(grid, cell)));
                    let mut loss = share
                        * (index.at(grid, cell)
                            * ridges
                            * (c / 100.0)
                            * (weather.days / YEAR_DAYS)
                            * TON_PER_ACRE
                            * bare);
                    if let Some(available) = available.as_deref_mut() {
                        let there = available[cell];
                        if there < loss {
                            balance.capped += (loss - there) * area;
                            loss = there;
                            available[cell] = 0.0;
                        } else {
                            available[cell] = there - loss;
                        }
                    }
                    let fine = unit(surface.fine_share.at(grid, cell));
                    tally.loss[cell] += loss;
                    tally.dust[cell] += fine * loss;
                    balance.eroded += loss * area;
                    balance.suspended += fine * (loss * area);
                    balance.left += (1.0 - fine) * (loss * area);
                }
            }
        }
    }
    balance.calm_days = calm_days(grid, weather, &inside, &bins);
    tally.write(grid, &inside, surface.density, outputs);
    Ok(balance)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_cover_every_cell_once_in_each_heading() {
        let grid = Grid::new(5, 4, 10.0).unwrap();
        let mut inside = vec![true; grid.len()];
        inside[7] = false;
        for heading in 0..8 {
            let mut seen = vec![0; grid.len()];
            for_each_line(&grid, heading, &inside, |line| {
                for pair in line.windows(2) {
                    assert_eq!(grid.neighbor(pair[0], (heading + 4) % 8), Some(pair[1]));
                }
                for &cell in line {
                    seen[cell] += 1;
                }
            });
            for cell in 0..grid.len() {
                assert_eq!(seen[cell], usize::from(inside[cell]), "heading {heading}");
            }
        }
    }

    #[test]
    fn a_wind_from_the_north_runs_down_each_column() {
        let grid = Grid::new(3, 3, 10.0).unwrap();
        let mut lines = Vec::new();
        for_each_line(&grid, 0, &[true; 9], |line| lines.push(line.to_vec()));
        assert_eq!(lines, vec![vec![0, 3, 6], vec![1, 4, 7], vec![2, 5, 8]]);
    }
}
