//! Coordinate systems from `.prj` files (WKT) and transforms between them.
//!
//! The gis extension reads a dataset's `.prj` file, and `gis:load-coordinate-system` sets the
//! coordinate system that datasets are transformed into. Here the WKT (ESRI or OGC names) is
//! turned into a PROJ string and run with `proj4rs`. Coordinates in a geographic system are
//! longitude and latitude in degrees, in that order.

use crate::{Error, Result};

/// A coordinate system.
#[derive(Clone)]
pub struct Crs {
    wkt: Option<String>,
    proj_string: String,
    proj: proj4rs::Proj,
}

impl std::fmt::Debug for Crs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Crs")
            .field("proj_string", &self.proj_string)
            .finish()
    }
}

impl PartialEq for Crs {
    fn eq(&self, other: &Self) -> bool {
        self.proj_string == other.proj_string
    }
}

impl Crs {
    /// From WKT, as in a `.prj` file.
    pub fn from_wkt(wkt: &str) -> Result<Crs> {
        let proj_string = proj_string_from_wkt(wkt)?;
        let mut crs = Crs::from_proj_string(&proj_string)?;
        crs.wkt = Some(wkt.trim().to_string());
        Ok(crs)
    }

    /// From a PROJ string such as `+proj=utm +zone=33 +datum=WGS84`.
    pub fn from_proj_string(s: &str) -> Result<Crs> {
        let proj =
            proj4rs::Proj::from_proj_string(s).map_err(|e| Error::Crs(format!("{s}: {e:?}")))?;
        Ok(Crs {
            wkt: None,
            proj_string: s.to_string(),
            proj,
        })
    }

    /// Longitude and latitude on WGS 84, which `gis:project-lat-lon` takes.
    pub fn wgs84() -> Crs {
        Crs::from_proj_string("+proj=longlat +datum=WGS84").expect("WGS 84 is supported")
    }

    pub fn wkt(&self) -> Option<&str> {
        self.wkt.as_deref()
    }

    pub fn proj_string(&self) -> &str {
        &self.proj_string
    }

    /// The ellipsoid's semi-major axis and inverse flattening (0 for a sphere), from the PROJ
    /// string.
    pub fn ellipsoid(&self) -> Option<(f64, f64)> {
        let param = |key: &str| {
            self.proj_string
                .split_whitespace()
                .find_map(|p| p.strip_prefix(key))
                .and_then(|v| v.parse::<f64>().ok())
        };
        if let (Some(a), Some(rf)) = (param("+a="), param("+rf=")) {
            return Some((a, rf));
        }
        if let Some(r) = param("+R=") {
            return Some((r, 0.0));
        }
        let wgs84 = self
            .proj_string
            .split_whitespace()
            .any(|p| p == "+datum=WGS84" || p == "+ellps=WGS84");
        wgs84.then_some((6_378_137.0, 298.257_223_563))
    }

    /// Radians per angular unit of a geographic system, from its WKT's `UNIT` (a degree is
    /// 0.0174532925199433 in most `.prj` files); a degree's, π/180, without one.
    pub fn angular_unit(&self) -> f64 {
        self.wkt
            .as_deref()
            .and_then(|w| parse_wkt(w).ok())
            .filter(|root| root.keyword() == "GEOGCS")
            .and_then(|root| root.child("UNIT").and_then(|u| u.number(1)))
            .unwrap_or(std::f64::consts::PI / 180.0)
    }

    pub fn is_geographic(&self) -> bool {
        self.proj.is_latlong()
    }

    /// One point from this system to `to`.
    pub fn transform(&self, to: &Crs, x: f64, y: f64) -> Result<(f64, f64)> {
        if self == to {
            return Ok((x, y));
        }
        let mut p = if self.is_geographic() {
            (x.to_radians(), y.to_radians(), 0.0)
        } else {
            (x, y, 0.0)
        };
        proj4rs::transform::transform(&self.proj, &to.proj, &mut p)
            .map_err(|e| Error::Crs(format!("({x}, {y}): {e:?}")))?;
        Ok(if to.is_geographic() {
            (p.0.to_degrees(), p.1.to_degrees())
        } else {
            (p.0, p.1)
        })
    }
}

// ---- WKT ----

#[derive(Debug, Clone, PartialEq)]
enum Wkt {
    Node(String, Vec<Wkt>),
    Text(String),
    Number(f64),
    Word(String),
}

impl Wkt {
    fn keyword(&self) -> &str {
        match self {
            Wkt::Node(k, _) => k,
            _ => "",
        }
    }

    fn args(&self) -> &[Wkt] {
        match self {
            Wkt::Node(_, a) => a,
            _ => &[],
        }
    }

    fn child(&self, keyword: &str) -> Option<&Wkt> {
        self.args()
            .iter()
            .find(|a| a.keyword().eq_ignore_ascii_case(keyword))
    }

    fn children<'a>(&'a self, keyword: &'a str) -> impl Iterator<Item = &'a Wkt> + 'a {
        self.args()
            .iter()
            .filter(move |a| a.keyword().eq_ignore_ascii_case(keyword))
    }

    fn name(&self) -> String {
        match self.args().first() {
            Some(Wkt::Text(s)) => s.clone(),
            _ => String::new(),
        }
    }

    fn number(&self, i: usize) -> Option<f64> {
        match self.args().get(i) {
            Some(Wkt::Number(n)) => Some(*n),
            _ => None,
        }
    }
}

fn parse_wkt(text: &str) -> Result<Wkt> {
    let chars: Vec<char> = text.chars().collect();
    let mut at = 0;
    let node = parse_item(&chars, &mut at)?;
    skip_space(&chars, &mut at);
    if at != chars.len() {
        return Err(Error::Crs(format!("unexpected text after the WKT at {at}")));
    }
    match node {
        Wkt::Node(..) => Ok(node),
        _ => Err(Error::Crs("the WKT has no keyword".into())),
    }
}

fn skip_space(chars: &[char], at: &mut usize) {
    while *at < chars.len() && chars[*at].is_whitespace() {
        *at += 1;
    }
}

fn parse_item(chars: &[char], at: &mut usize) -> Result<Wkt> {
    skip_space(chars, at);
    let Some(&c) = chars.get(*at) else {
        return Err(Error::Crs("the WKT ends early".into()));
    };
    if c == '"' {
        let mut s = String::new();
        *at += 1;
        loop {
            match chars.get(*at) {
                None => return Err(Error::Crs("a quoted name in the WKT isn't closed".into())),
                // WKT doubles a quote inside a name.
                Some('"') if chars.get(*at + 1) == Some(&'"') => {
                    s.push('"');
                    *at += 2;
                }
                Some('"') => {
                    *at += 1;
                    return Ok(Wkt::Text(s));
                }
                Some(&ch) => {
                    s.push(ch);
                    *at += 1;
                }
            }
        }
    }
    let start = *at;
    while *at < chars.len() && !matches!(chars[*at], '[' | '(' | ']' | ')' | ',') {
        *at += 1;
    }
    let word: String = chars[start..*at]
        .iter()
        .collect::<String>()
        .trim()
        .to_string();
    skip_space(chars, at);
    if matches!(chars.get(*at), Some('[' | '(')) {
        *at += 1;
        let mut args = Vec::new();
        loop {
            skip_space(chars, at);
            if matches!(chars.get(*at), Some(']' | ')')) {
                *at += 1;
                break;
            }
            args.push(parse_item(chars, at)?);
            skip_space(chars, at);
            match chars.get(*at) {
                Some(',') => *at += 1,
                Some(']' | ')') => {
                    *at += 1;
                    break;
                }
                _ => return Err(Error::Crs(format!("expected , or ] in the WKT at {at}"))),
            }
        }
        return Ok(Wkt::Node(word.to_ascii_uppercase(), args));
    }
    if word.is_empty() {
        return Err(Error::Crs(format!("empty value in the WKT at {start}")));
    }
    Ok(match word.parse::<f64>() {
        Ok(n) => Wkt::Number(n),
        Err(_) => Wkt::Word(word),
    })
}

/// Lowercase with spaces as underscores, so ESRI and OGC spellings compare equal.
fn normalize(name: &str) -> String {
    name.trim().to_ascii_lowercase().replace([' ', '-'], "_")
}

/// The PROJ string for a WKT coordinate system (`GEOGCS` or `PROJCS`).
pub fn proj_string_from_wkt(wkt: &str) -> Result<String> {
    let root = parse_wkt(wkt)?;
    match root.keyword() {
        "GEOGCS" => {
            let mut out = String::from("+proj=longlat");
            geographic_params(&root, &mut out)?;
            Ok(out)
        }
        "PROJCS" => projected(&root),
        other => Err(Error::Crs(format!(
            "{other} coordinate systems aren't supported (GEOGCS and PROJCS are)"
        ))),
    }
}

/// The ellipsoid, datum and prime meridian of a `GEOGCS`; returns degrees per angular unit.
fn geographic_params(geogcs: &Wkt, out: &mut String) -> Result<f64> {
    let datum = geogcs
        .child("DATUM")
        .ok_or_else(|| Error::Crs("GEOGCS has no DATUM".into()))?;
    let spheroid = datum
        .child("SPHEROID")
        .or_else(|| datum.child("ELLIPSOID"))
        .ok_or_else(|| Error::Crs("DATUM has no SPHEROID".into()))?;
    let a = spheroid
        .number(1)
        .ok_or_else(|| Error::Crs("SPHEROID has no semi-major axis".into()))?;
    let rf = spheroid.number(2).unwrap_or(0.0);
    if rf == 0.0 {
        out.push_str(&format!(" +R={a}"));
    } else {
        out.push_str(&format!(" +a={a} +rf={rf}"));
    }
    let datum_name = normalize(&datum.name())
        .trim_start_matches("d_")
        .replace('_', "");
    if let Some(towgs84) = datum.child("TOWGS84") {
        let values: Vec<String> = towgs84
            .args()
            .iter()
            .filter_map(|a| match a {
                Wkt::Number(n) => Some(n.to_string()),
                _ => None,
            })
            .collect();
        out.push_str(&format!(" +towgs84={}", values.join(",")));
    } else if matches!(
        datum_name.as_str(),
        "wgs1984"
            | "worldgeodeticsystem1984"
            | "northamerican1983"
            | "etrs1989"
            | "europeanterrestrialreferencesystem1989"
    ) {
        // These agree with WGS 84 to within a meter, and PROJ treats them so.
        out.push_str(" +towgs84=0,0,0");
    }
    let degrees_per_unit = match geogcs.child("UNIT").and_then(|u| u.number(1)) {
        Some(radians) => radians.to_degrees(),
        None => 1.0,
    };
    if let Some(pm) = geogcs.child("PRIMEM").and_then(|p| p.number(1))
        && pm != 0.0
    {
        out.push_str(&format!(" +pm={}", pm * degrees_per_unit));
    }
    Ok(degrees_per_unit)
}

fn projected(projcs: &Wkt) -> Result<String> {
    let geogcs = projcs
        .child("GEOGCS")
        .ok_or_else(|| Error::Crs("PROJCS has no GEOGCS".into()))?;
    let method = projcs
        .child("PROJECTION")
        .map(|p| normalize(&p.name()))
        .ok_or_else(|| Error::Crs("PROJCS has no PROJECTION".into()))?;
    let proj = match method.as_str() {
        "transverse_mercator" | "gauss_kruger" => "tmerc",
        "mercator" | "mercator_1sp" | "mercator_2sp" | "mercator_auxiliary_sphere" => "merc",
        "lambert_conformal_conic"
        | "lambert_conformal_conic_1sp"
        | "lambert_conformal_conic_2sp" => "lcc",
        "albers" | "albers_conic_equal_area" | "albers_equal_area" => "aea",
        "lambert_azimuthal_equal_area" => "laea",
        "polar_stereographic"
        | "stereographic_north_pole"
        | "stereographic_south_pole"
        | "stereographic" => "stere",
        "oblique_stereographic" | "double_stereographic" => "sterea",
        "equirectangular" | "equidistant_cylindrical" | "plate_carree" => "eqc",
        "cylindrical_equal_area" | "lambert_cylindrical_equal_area" => "cea",
        "mollweide" => "moll",
        "miller_cylindrical" => "mill",
        "azimuthal_equidistant" => "aeqd",
        "krovak" => "krovak",
        other => {
            return Err(Error::Crs(format!(
                "the projection {other} isn't supported"
            )));
        }
    };
    let linear = projcs
        .children("UNIT")
        .last()
        .and_then(|u| u.number(1))
        .unwrap_or(1.0);
    let mut ellipsoid = String::new();
    let degrees_per_unit = geographic_params(geogcs, &mut ellipsoid)?;

    let mut params: Vec<(&str, f64)> = Vec::new();
    let mut lat_ts = None;
    for p in projcs.children("PARAMETER") {
        let Some(value) = p.number(1) else { continue };
        let angle = value * degrees_per_unit;
        match normalize(&p.name()).as_str() {
            "false_easting" | "easting_at_false_origin" => params.push(("x_0", value * linear)),
            "false_northing" | "northing_at_false_origin" => params.push(("y_0", value * linear)),
            "central_meridian"
            | "longitude_of_origin"
            | "longitude_of_center"
            | "longitude_of_centre"
            | "longitude_of_natural_origin"
            | "longitude_of_false_origin" => params.push(("lon_0", angle)),
            "latitude_of_origin"
            | "latitude_of_center"
            | "latitude_of_centre"
            | "latitude_of_natural_origin"
            | "latitude_of_false_origin" => params.push(("lat_0", angle)),
            "scale_factor" | "scale_factor_at_natural_origin" => params.push(("k_0", value)),
            "standard_parallel_1" | "latitude_of_1st_standard_parallel" => {
                lat_ts = Some(angle);
                params.push(("lat_1", angle));
            }
            "standard_parallel_2" | "latitude_of_2nd_standard_parallel" => {
                params.push(("lat_2", angle))
            }
            "azimuth" => params.push(("alpha", angle)),
            _ => {}
        }
    }
    let get = |params: &[(&str, f64)], k: &str| params.iter().find(|p| p.0 == k).map(|p| p.1);
    match proj {
        // A standard parallel is a latitude of true scale for these.
        "merc" | "eqc" | "cea" => {
            params.retain(|p| p.0 != "lat_1");
            if let Some(ts) = lat_ts {
                params.push(("lat_ts", ts));
            }
        }
        "stere" if method != "stereographic" => {
            // Polar: the pole is on the side of the latitude given.
            let lat = lat_ts.or_else(|| get(&params, "lat_0")).unwrap_or(90.0);
            let pole = if method.contains("south") || lat < 0.0 {
                -90.0
            } else {
                90.0
            };
            params.retain(|p| p.0 != "lat_0" && p.0 != "lat_1");
            params.push(("lat_0", pole));
            if lat.abs() != 90.0 {
                params.push(("lat_ts", lat));
            }
        }
        "lcc" if get(&params, "lat_1").is_none() => {
            // One standard parallel: the latitude of origin.
            if let Some(lat0) = get(&params, "lat_0") {
                params.push(("lat_1", lat0));
            }
        }
        _ => {}
    }

    let mut out = format!("+proj={proj}");
    for (k, v) in params {
        out.push_str(&format!(" +{k}={v}"));
    }
    out.push_str(&ellipsoid);
    if linear != 1.0 {
        out.push_str(&format!(" +to_meter={linear}"));
    } else {
        out.push_str(" +units=m");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) const UTM33_ESRI: &str = r#"PROJCS["WGS_1984_UTM_Zone_33N",GEOGCS["GCS_WGS_1984",DATUM["D_WGS_1984",SPHEROID["WGS_1984",6378137.0,298.257223563]],PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]],PROJECTION["Transverse_Mercator"],PARAMETER["False_Easting",500000.0],PARAMETER["False_Northing",0.0],PARAMETER["Central_Meridian",15.0],PARAMETER["Scale_Factor",0.9996],PARAMETER["Latitude_Of_Origin",0.0],UNIT["Meter",1.0]]"#;

    const UTM33_OGC: &str = r#"PROJCS["WGS 84 / UTM zone 33N",
        GEOGCS["WGS 84",
            DATUM["WGS_1984", SPHEROID["WGS 84",6378137,298.257223563,AUTHORITY["EPSG","7030"]],
                AUTHORITY["EPSG","6326"]],
            PRIMEM["Greenwich",0], UNIT["degree",0.0174532925199433]],
        PROJECTION["Transverse_Mercator"],
        PARAMETER["latitude_of_origin",0], PARAMETER["central_meridian",15],
        PARAMETER["scale_factor",0.9996], PARAMETER["false_easting",500000],
        PARAMETER["false_northing",0],
        UNIT["metre",1,AUTHORITY["EPSG","9001"]], AXIS["Easting",EAST], AXIS["Northing",NORTH],
        AUTHORITY["EPSG","32633"]]"#;

    const LCC_ESRI: &str = r#"PROJCS["USA_Contiguous_Lambert_Conformal_Conic",GEOGCS["GCS_North_American_1983",DATUM["D_North_American_1983",SPHEROID["GRS_1980",6378137.0,298.257222101]],PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]],PROJECTION["Lambert_Conformal_Conic"],PARAMETER["False_Easting",0.0],PARAMETER["False_Northing",0.0],PARAMETER["Central_Meridian",-96.0],PARAMETER["Standard_Parallel_1",33.0],PARAMETER["Standard_Parallel_2",45.0],PARAMETER["Latitude_Of_Origin",39.0],UNIT["Meter",1.0]]"#;

    const ALBERS_FEET: &str = r#"PROJCS["test_albers_feet",GEOGCS["GCS_North_American_1983",DATUM["D_North_American_1983",SPHEROID["GRS_1980",6378137.0,298.257222101]],PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]],PROJECTION["Albers"],PARAMETER["False_Easting",1000.0],PARAMETER["False_Northing",2000.0],PARAMETER["Central_Meridian",-96.0],PARAMETER["Standard_Parallel_1",29.5],PARAMETER["Standard_Parallel_2",45.5],PARAMETER["Latitude_Of_Origin",23.0],UNIT["Foot_US",0.3048006096012192]]"#;

    const WGS84_ESRI: &str = r#"GEOGCS["GCS_WGS_1984",DATUM["D_WGS_1984",SPHEROID["WGS_1984",6378137.0,298.257223563]],PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]]"#;

    fn close(a: (f64, f64), b: (f64, f64), tol: f64) -> bool {
        (a.0 - b.0).abs() <= tol && (a.1 - b.1).abs() <= tol
    }

    #[test]
    fn utm_matches_published_values() {
        let utm = Crs::from_wkt(UTM33_ESRI).unwrap();
        let ll = Crs::wgs84();
        assert!(!utm.is_geographic() && ll.is_geographic());
        // On the central meridian the easting is the false easting and the northing is the
        // meridian arc (4,984,944.378 m to 45 degrees on WGS 84) times the scale factor.
        let p = ll.transform(&utm, 15.0, 45.0).unwrap();
        assert!(close(p, (500_000.0, 4_984_944.378 * 0.9996), 1e-3), "{p:?}");
        assert!(close(
            ll.transform(&utm, 15.0, 0.0).unwrap(),
            (500_000.0, 0.0),
            1e-6
        ));
        // Off the meridian: round trip.
        let p = ll.transform(&utm, 15.5, 45.0).unwrap();
        let back = utm.transform(&ll, p.0, p.1).unwrap();
        assert!(close(back, (15.5, 45.0), 1e-9), "{back:?}");
    }

    #[test]
    fn esri_and_ogc_names_give_the_same_system() {
        let esri = Crs::from_wkt(UTM33_ESRI).unwrap();
        let ogc = Crs::from_wkt(UTM33_OGC).unwrap();
        let ll = Crs::wgs84();
        let a = ll.transform(&esri, 15.3, 45.2).unwrap();
        let b = ll.transform(&ogc, 15.3, 45.2).unwrap();
        assert!(close(a, b, 1e-9));
        let geo = Crs::from_wkt(WGS84_ESRI).unwrap();
        assert!(geo.is_geographic());
        assert!(close(geo.transform(&esri, 15.3, 45.2).unwrap(), a, 1e-6));
    }

    #[test]
    fn conic_projections_put_the_origin_at_the_false_origin() {
        let ll = Crs::wgs84();
        let lcc = Crs::from_wkt(LCC_ESRI).unwrap();
        assert!(lcc.proj_string().contains("+proj=lcc"));
        assert!(close(
            ll.transform(&lcc, -96.0, 39.0).unwrap(),
            (0.0, 0.0),
            1e-6
        ));
        let p = ll.transform(&lcc, -90.0, 40.0).unwrap();
        assert!(close(
            lcc.transform(&ll, p.0, p.1).unwrap(),
            (-90.0, 40.0),
            1e-9
        ));

        // US survey feet: the false origin is given in feet and results come out in feet.
        let aea = Crs::from_wkt(ALBERS_FEET).unwrap();
        assert!(aea.proj_string().contains("+to_meter=0.3048006096012192"));
        let o = ll.transform(&aea, -96.0, 23.0).unwrap();
        assert!(close(o, (1000.0, 2000.0), 1e-6), "{o:?}");
        let p = ll.transform(&aea, -95.0, 23.0).unwrap();
        assert!(
            p.0 > 1000.0 + 300_000.0,
            "a degree east is over 300,000 feet: {p:?}"
        );
    }

    #[test]
    fn unsupported_systems_are_reported() {
        assert!(Crs::from_wkt("GEOCCS[\"x\"]").is_err());
        let odd = UTM33_ESRI.replace("Transverse_Mercator", "Bonne");
        let e = Crs::from_wkt(&odd).unwrap_err().to_string();
        assert!(e.contains("bonne"), "{e}");
        assert!(Crs::from_wkt("PROJCS[\"x\"").is_err());
    }
}
