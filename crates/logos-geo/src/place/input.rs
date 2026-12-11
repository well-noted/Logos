//! What the user types for a region, and the numbers shown beside it before anything is
//! fetched: a point or a rectangle as decimal degrees, degrees and
//! minutes, or UTM; and the area, the patch count at a patch size, the size class and an
//! estimated download size.
//!
//! Nothing here touches the network. The download estimate is made from how many tiles cover
//! the area and a typical file size for each source; the named press asks the servers for the
//! real sizes ([`crate::place::fetch::plan`]) and says them before anything is fetched.

use crate::place::fetch::{Want, human_bytes};
use crate::place::region::{Region, SizeClass, utm_crs};
use crate::place::sources;
use crate::{Crs, Error, Result};

/// A point as the user typed it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Point {
    LonLat {
        lon: f64,
        lat: f64,
    },
    Utm {
        zone: u8,
        south: bool,
        easting: f64,
        northing: f64,
    },
}

impl Point {
    /// Longitude and latitude in degrees on WGS 84.
    pub fn lon_lat(&self) -> Result<(f64, f64)> {
        match *self {
            Point::LonLat { lon, lat } => Ok((lon, lat)),
            Point::Utm {
                zone,
                south,
                easting,
                northing,
            } => utm_crs(zone, south)?.transform(&Crs::wgs84(), easting, northing),
        }
    }
}

enum Tok {
    Num(f64),
    /// `N`, `S`, `E` or `W`.
    Hemi(char),
    Sep,
}

fn bad(text: &str, why: &str) -> Error {
    Error::Invalid(format!("can't read \"{text}\" as a place: {why}"))
}

fn tokens(text: &str) -> Result<Vec<Tok>> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_digit()
            || ((c == '-' || c == '+' || c == '\u{2212}')
                && chars
                    .get(i + 1)
                    .is_some_and(|d| d.is_ascii_digit() || *d == '.'))
            || (c == '.' && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit()))
        {
            let neg = c == '-' || c == '\u{2212}';
            let start = if c == '-' || c == '+' || c == '\u{2212}' {
                i + 1
            } else {
                i
            };
            let mut j = start;
            while j < chars.len() && (chars[j].is_ascii_digit() || chars[j] == '.') {
                j += 1;
            }
            let s: String = chars[start..j].iter().collect();
            let v: f64 = s.parse().map_err(|_| bad(text, "a number is malformed"))?;
            out.push(Tok::Num(if neg { -v } else { v }));
            i = j;
        } else if c.is_alphabetic() {
            let mut j = i;
            while j < chars.len() && chars[j].is_alphabetic() {
                j += 1;
            }
            let w: String = chars[i..j].iter().collect::<String>().to_lowercase();
            match w.as_str() {
                "n" | "north" => out.push(Tok::Hemi('N')),
                "s" | "south" => out.push(Tok::Hemi('S')),
                "e" | "east" => out.push(Tok::Hemi('E')),
                "w" | "west" => out.push(Tok::Hemi('W')),
                _ => return Err(bad(text, &format!("\"{w}\" isn't N, S, E or W"))),
            }
            i = j;
        } else if c == ',' || c == ';' {
            out.push(Tok::Sep);
            i += 1;
        } else {
            // Spaces and the degree, minute and second marks.
            i += 1;
        }
    }
    Ok(out)
}

/// Degrees, or degrees and minutes, or degrees, minutes and seconds; the sign of the first
/// number carries over to all of them.
fn dms(nums: &[f64], text: &str) -> Result<f64> {
    let Some(&first) = nums.first() else {
        return Err(bad(text, "a coordinate has no number"));
    };
    if nums.len() > 3 {
        return Err(bad(
            text,
            "a coordinate has more than degrees, minutes and seconds",
        ));
    }
    let neg = first < 0.0 || (first == 0.0 && first.is_sign_negative());
    let mut v = first.abs();
    if let Some(m) = nums.get(1) {
        if !(0.0..60.0).contains(m) {
            return Err(bad(text, "minutes must be from 0 to 60"));
        }
        v += m / 60.0;
    }
    if let Some(s) = nums.get(2) {
        if !(0.0..60.0).contains(s) {
            return Err(bad(text, "seconds must be from 0 to 60"));
        }
        v += s / 3600.0;
    }
    Ok(if neg { -v } else { v })
}

/// A UTM band letter (`C` to `M` are south of the equator, `N` to `X` north), as MGRS writes
/// the zone: "12T".
/// A UTM latitude band: C to X without I and O, in 8-degree steps from 80 S (X is 12).
/// Returns the band's southern and northern latitude.
fn band_lats(letter: char) -> Option<(f64, f64)> {
    let l = letter.to_ascii_uppercase();
    if !('C'..='X').contains(&l) || l == 'I' || l == 'O' {
        return None;
    }
    let mut k = l as i32 - 'C' as i32;
    if l > 'I' {
        k -= 1;
    }
    if l > 'O' {
        k -= 1;
    }
    let south = -80.0 + 8.0 * k as f64;
    Some((south, if l == 'X' { 84.0 } else { south + 8.0 }))
}

/// Whether a northing could belong to the band: its latitude range turned into meters (about
/// 111.1 km a degree, 100 km of slack for the zone's tilt) with the southern false northing.
fn northing_in_band(letter: char, northing: f64) -> bool {
    let Some((lo, hi)) = band_lats(letter) else {
        return false;
    };
    let meters = |lat: f64| lat * 111_100.0 * 0.9996 + if lat < 0.0 { 10_000_000.0 } else { 0.0 };
    let (a, b) = (meters(lo), meters(hi));
    let (a, b) = if lo < 0.0 && hi > 0.0 {
        (0.0, 10_000_000.0)
    } else if lo < 0.0 {
        (a, meters(hi.min(-1e-9)))
    } else {
        (a, b)
    };
    northing >= a.min(b) - 100_000.0 && northing <= a.max(b) + 100_000.0
}

fn parse_utm(text: &str) -> Option<Result<Point>> {
    let lower = text.to_lowercase();
    let cleaned = lower.replace([',', ';'], " ");
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    // A UTM position says so: the word "utm" or "zone", or a zone number with a letter, as
    // "12T" or "12N". Without that, three numbers are degrees, minutes and seconds.
    // A zone with a letter counts only beside an easting or northing (a number of 1000 or
    // more): "48N 114W" is whole degrees, not two zones.
    let has_meters = words
        .iter()
        .any(|w| w.parse::<f64>().is_ok_and(|v| v.abs() >= 1000.0));
    let says = words.iter().any(|w| *w == "utm" || *w == "zone")
        || has_meters
            && words
                .iter()
                .any(|w| matches!(*w, "n" | "s" | "north" | "south"))
        || has_meters
            && words.iter().any(|w| {
                let digits = w.trim_end_matches(|c: char| c.is_ascii_alphabetic());
                !digits.is_empty()
                    && digits.len() <= 2
                    && digits.chars().all(|c| c.is_ascii_digit())
                    && digits.len() < w.len()
                    && w.len() <= 3
            });
    if !says {
        return None;
    }
    let mut zone: Option<u8> = None;
    let mut south: Option<bool> = None;
    let mut band: Option<char> = None;
    let mut nums: Vec<f64> = Vec::new();
    for w in words {
        if w == "utm" || w == "zone" || w == "m" {
            continue;
        }
        if let Ok(v) = w.parse::<f64>() {
            if zone.is_none() && v.fract() == 0.0 && (1.0..=60.0).contains(&v) && nums.is_empty() {
                zone = Some(v as u8);
            } else {
                nums.push(v);
            }
            continue;
        }
        match w {
            "north" | "n" => south = Some(false),
            "south" | "s" => south = Some(true),
            _ => {
                let digits: String = w.chars().take_while(|c| c.is_ascii_digit()).collect();
                let letter: String = w.chars().skip(digits.len()).collect();
                let (Ok(z), 1) = (digits.parse::<u8>(), letter.chars().count()) else {
                    return Some(Err(bad(
                        text,
                        &format!("\"{w}\" isn't part of a UTM position"),
                    )));
                };
                if zone.is_some() {
                    return Some(Err(bad(text, "two zones")));
                }
                zone = Some(z);
                let l = letter.chars().next().expect("one letter");
                match band_lats(l) {
                    Some((lo, _)) => {
                        band = Some(l);
                        south = Some(lo < 0.0);
                    }
                    None => {
                        return Some(Err(bad(
                            text,
                            &format!("\"{l}\" isn't a UTM band letter (C to X, not I or O)"),
                        )));
                    }
                }
            }
        }
    }
    let result = (|| {
        let zone = zone.ok_or_else(|| bad(text, "no UTM zone (1 to 60)"))?;
        if !(1..=60).contains(&zone) {
            return Err(bad(text, "the UTM zone is from 1 to 60"));
        }
        let south =
            south.ok_or_else(|| bad(text, "say north or south (or the zone's band letter)"))?;
        let [easting, northing] = nums[..] else {
            return Err(bad(
                text,
                "a UTM position is a zone, an easting and a northing",
            ));
        };
        if !(100_000.0..900_000.0).contains(&easting) {
            return Err(bad(text, "the easting is from 100,000 to 900,000 m"));
        }
        if !(0.0..=10_000_000.0).contains(&northing) {
            return Err(bad(text, "the northing is from 0 to 10,000,000 m"));
        }
        if let Some(l) = band
            && !northing_in_band(l, northing)
        {
            return Err(bad(
                text,
                &format!(
                    "the northing {northing} doesn't fit band {}: a letter after the zone is a                      latitude band, not north or south. Write \"zone {zone} south\" or                      \"zone {zone} north\" to say the hemisphere",
                    l.to_ascii_uppercase()
                ),
            ));
        }
        Ok(Point::Utm {
            zone,
            south,
            easting,
            northing,
        })
    })();
    Some(result)
}

/// Reads a point: "48.5, -114", "48.5N 114W", `48°30'N 114°00'W`, "utm 11 north 300000 5370000" or
/// "11T 300000 5370000". Two bare numbers are latitude, then longitude (as map sites write
/// them).
pub fn parse_point(text: &str) -> Result<Point> {
    if let Some(r) = parse_utm(text) {
        return r;
    }
    let toks = tokens(text)?;
    let mut groups: Vec<(Vec<f64>, Option<char>)> = Vec::new();
    let mut cur: Vec<f64> = Vec::new();
    let any_hemi = toks.iter().any(|t| matches!(t, Tok::Hemi(_)));
    for t in toks {
        match t {
            Tok::Num(v) => cur.push(v),
            Tok::Hemi(h) => {
                groups.push((std::mem::take(&mut cur), Some(h)));
            }
            Tok::Sep if !any_hemi => groups.push((std::mem::take(&mut cur), None)),
            Tok::Sep => {}
        }
    }
    if !cur.is_empty() {
        groups.push((cur, None));
    }
    // "48.5 -114.25": two bare numbers with nothing between them.
    if groups.len() == 1 && !any_hemi && groups[0].0.len() == 2 {
        let (nums, _) = groups.remove(0);
        groups = nums.into_iter().map(|n| (vec![n], None)).collect();
    }
    if groups.len() != 2 {
        return Err(bad(text, "expected a latitude and a longitude"));
    }
    let mut lat = None;
    let mut lon = None;
    for (i, (nums, hemi)) in groups.iter().enumerate() {
        let mut v = dms(nums, text)?;
        let axis_lat = match hemi {
            Some('N') | Some('S') => true,
            Some(_) => false,
            None => i == 0,
        };
        if matches!(hemi, Some('S') | Some('W')) {
            v = -v.abs();
        }
        let slot = if axis_lat { &mut lat } else { &mut lon };
        if slot.replace(v).is_some() {
            return Err(bad(text, "two latitudes or two longitudes"));
        }
    }
    let (lat, lon) = (lat.expect("two groups"), lon.expect("two groups"));
    if !(-90.0..=90.0).contains(&lat) {
        return Err(bad(text, "latitude is from -90 to 90"));
    }
    if !(-180.0..=180.0).contains(&lon) {
        return Err(bad(text, "longitude is from -180 to 180"));
    }
    Ok(Point::LonLat { lon, lat })
}

/// A rectangle from two opposite corners, each as [`parse_point`] reads it (UTM corners must
/// be in one zone, and the rectangle is then square to that zone's grid).
pub fn rectangle_from_corners(a: &str, b: &str) -> Result<Region> {
    let (pa, pb) = (parse_point(a)?, parse_point(b)?);
    if let (
        Point::Utm {
            zone: za,
            south: sa,
            easting: ea,
            northing: na,
        },
        Point::Utm {
            zone: zb,
            south: sb,
            easting: eb,
            northing: nb,
        },
    ) = (pa, pb)
    {
        if (za, sa) != (zb, sb) {
            return Err(Error::Invalid(
                "the two corners are in different UTM zones".into(),
            ));
        }
        let utm = utm_crs(za, sa)?;
        let wgs = Crs::wgs84();
        let (x0, x1, y0, y1) = (ea.min(eb), ea.max(eb), na.min(nb), na.max(nb));
        let mut ring = Vec::new();
        for (x, y) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
            ring.push(utm.transform(&wgs, x, y)?);
        }
        return Region::polygon(ring);
    }
    let ((lon_a, lat_a), (lon_b, lat_b)) = (pa.lon_lat()?, pb.lon_lat()?);
    Region::rectangle(
        lon_a.min(lon_b),
        lat_a.min(lat_b),
        lon_a.max(lon_b),
        lat_a.max(lat_b),
    )
}

/// A typical size of one Copernicus GLO-30 tile (1 degree), in bytes. An estimate (the files
/// run from about 5 MB over water and flat country to over 40 MB in mountains).
pub const DEM_TILE_TYPICAL_BYTES: u64 = 30_000_000;
/// A typical size of one ESA WorldCover tile (3 degrees), in bytes: an estimate, as above.
pub const WORLDCOVER_TILE_TYPICAL_BYTES: u64 = 100_000_000;

/// The numbers shown beside a region.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    pub area_km2: f64,
    pub utm_zone: u8,
    pub south: bool,
    pub patch_size_m: f64,
    /// Patches in the rectangle NetLogo's world holds.
    pub patches: u64,
    /// Of those, patches whose centers are inside the outline.
    pub patches_inside: u64,
    pub size_class: SizeClass,
    pub dem_tiles: usize,
    pub worldcover_tiles: usize,
    /// Estimated bytes of the tile files (Overpass answers are not counted: their size isn't
    /// known until they are fetched).
    pub estimated_bytes: u64,
    /// Things to say beside the numbers, in plain words.
    pub notes: Vec<String>,
}

impl Summary {
    pub fn estimated_download_text(&self) -> String {
        format!("about {}", human_bytes(self.estimated_bytes))
    }
}

/// The summary for a region at a patch size, for what `want` asks for.
pub fn summarize(region: &Region, patch_size_m: f64, want: Want) -> Result<Summary> {
    let grid = region.patch_grid(patch_size_m)?;
    let bbox = region.bbox();
    let dem_tiles = if want.elevation {
        sources::dem_tiles_for(sources::SourceId::CopernicusDemGlo30, bbox).len()
    } else {
        0
    };
    let worldcover_tiles = if want.land_cover {
        sources::worldcover_tiles_for(bbox).len()
    } else {
        0
    };
    let mut notes = Vec::new();
    if patch_size_m < 30.0 && want.elevation {
        notes.push(
            "Patches smaller than 30 m: the elevation is Copernicus's 30 m grid interpolated, \
not more detailed."
                .to_string(),
        );
    }
    let class = grid.size_class();
    if class != SizeClass::RunsWell {
        notes.push(format!(
            "NetLogo size class: {} ({} patches).",
            class.name(),
            grid.patch_count()
        ));
    }
    if want.roads || want.lakes || want.waterways {
        notes.push("OpenStreetMap answers are of unknown size until fetched.".to_string());
    }
    Ok(Summary {
        area_km2: region.area_m2()? / 1e6,
        utm_zone: grid.zone,
        south: grid.south,
        patch_size_m,
        patches: grid.patch_count(),
        patches_inside: grid.inside_count(),
        size_class: class,
        dem_tiles,
        worldcover_tiles,
        estimated_bytes: dem_tiles as u64 * DEM_TILE_TYPICAL_BYTES
            + worldcover_tiles as u64 * WORLDCOVER_TILE_TYPICAL_BYTES,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ll(text: &str) -> (f64, f64) {
        parse_point(text).unwrap().lon_lat().unwrap()
    }

    #[test]
    fn decimal_degrees_are_latitude_then_longitude() {
        assert_eq!(ll("48.5, -114"), (-114.0, 48.5));
        assert_eq!(ll("48.5 -114.25"), (-114.25, 48.5));
    }

    #[test]
    fn hemisphere_letters_decide_the_axis_and_sign() {
        assert_eq!(ll("114W 48.5N"), (-114.0, 48.5));
        assert_eq!(ll("38.68 N, 0.36 W"), (-0.36, 38.68));
        assert_eq!(ll("33.9 south 18.4 east"), (18.4, -33.9));
    }

    // 48 degrees 30 minutes = 48.5; 114 degrees 15 minutes 36 seconds = 114 + 0.26 = 114.26
    #[test]
    fn whole_degrees_with_hemisphere_letters_are_not_utm() {
        assert_eq!(ll("48N 114W"), (-114.0, 48.0));
        assert_eq!(ll("45N, 9E"), (9.0, 45.0));
        assert_eq!(ll("48N, -114"), (-114.0, 48.0));
        assert_eq!(ll("34S 18E"), (18.0, -34.0));
    }

    #[test]
    fn degrees_minutes_and_seconds() {
        let (lon, lat) = ll("48°30′N 114°15′36″W");
        assert!((lat - 48.5).abs() < 1e-12);
        assert!((lon + 114.26).abs() < 1e-12, "{lon}");
        let (lon, lat) = ll("48 30 N, 114 15 36 W");
        assert!((lat - 48.5).abs() < 1e-12 && (lon + 114.26).abs() < 1e-12);
        // The sign of the degrees carries over to the minutes.
        let (lon, _) = ll("48.5, -114 30");
        assert!((lon + 114.5).abs() < 1e-12);
    }

    #[test]
    fn nonsense_is_refused_with_a_reason() {
        for t in [
            "",
            "48.5",
            "91, 0",
            "0, 181",
            "48.5N 114.2N",
            "x, y",
            "48 75 N 114 W",
        ] {
            assert!(parse_point(t).is_err(), "{t}");
        }
    }

    // On a zone's central meridian (easting 500,000 m) longitude is the zone's: zone 12 is
    // -111. At the equator the northing is 0. At 45 degrees north the meridian arc is
    // 4,984,944.38 m; times the scale factor 0.9996 that is 4,982,950.40 m.
    #[test]
    fn utm_positions_on_the_central_meridian() {
        let (lon, lat) = ll("utm 12N 500000 0");
        assert!(
            (lon + 111.0).abs() < 1e-9 && lat.abs() < 1e-9,
            "{lon} {lat}"
        );
        let (lon, lat) = ll("12T 500000 4982950.4");
        assert!((lon + 111.0).abs() < 1e-7, "{lon}");
        assert!((lat - 45.0).abs() < 1e-5, "{lat}");
        // South of the equator: band G (48 to 40 S), and a northing of 10,000,000 minus the distance.
        let (lon, lat) = ll("zone 12 south 500000 10000000");
        assert!((lon + 111.0).abs() < 1e-9 && lat.abs() < 1e-9);
        let (_, lat) = ll("12G 500000 5017049.6");
        assert!((lat + 45.0).abs() < 1e-5, "{lat}");
    }

    #[test]
    fn a_band_letter_must_agree_with_the_northing() {
        // Cape Town (34 H, southern), Sydney (56 H), and a northern case (Montana, 11 U).
        let (lon, lat) = ll("34H 262000 6243000");
        assert!(
            (lon - 18.4).abs() < 0.1 && (lat + 33.9).abs() < 0.1,
            "{lon} {lat}"
        );
        let (lon, lat) = ll("56H 334000 6252000");
        assert!(
            (lon - 151.2).abs() < 0.1 && (lat + 33.9).abs() < 0.1,
            "{lon} {lat}"
        );
        let (_, lat) = ll("11U 300000 5370000");
        assert!((lat - 48.5).abs() < 0.5, "{lat}");
        // "34S" is band S (north); with a southern northing it is an error that says how.
        let e = parse_point("34S 300000 6250000").unwrap_err().to_string();
        assert!(e.contains("zone 34 south"), "{e}");
        let (_, lat) = ll("zone 34 south 300000 6250000");
        assert!((lat + 33.0).abs() < 2.0, "{lat}");
        let (_, lat) = ll("34 S 300000 6250000");
        assert!(lat < 0.0);
        // A northern northing with a southern band, and a southern one with "N", disagree.
        assert!(parse_point("34H 300000 4000000").is_err());
        assert!(parse_point("11N 300000 5370000").is_err());
        // Bands I and O don't exist; A, B, Y and Z are polar.
        for t in [
            "34I 300000 6250000",
            "34O 300000 6250000",
            "34A 300000 6250000",
            "34Z 300000 6250000",
        ] {
            assert!(parse_point(t).is_err(), "{t}");
        }
    }

    #[test]
    fn utm_needs_a_hemisphere_and_sane_numbers() {
        assert!(parse_point("utm 12 500000 4982950").is_err());
        assert!(parse_point("12T 50000 4982950").is_err());
        assert!(parse_point("61N 500000 4982950").is_err());
        assert!(parse_point("12T 500000").is_err());
    }

    #[test]
    fn a_rectangle_from_two_corners_in_any_order() {
        let r = rectangle_from_corners("49, -113", "48, -114").unwrap();
        let b = r.bbox();
        assert_eq!(
            (b.min_x, b.max_x, b.min_y, b.max_y),
            (-114.0, -113.0, 48.0, 49.0)
        );
    }

    // Two UTM corners 10 km by 6 km apart enclose 60 km2 whatever their order.
    #[test]
    fn a_utm_rectangle_has_its_own_area() {
        let r = rectangle_from_corners("12T 500000 5000000", "12T 510000 5006000").unwrap();
        let km2 = r.area_m2().unwrap() / 1e6;
        assert!((km2 - 60.0).abs() < 0.01, "{km2}");
        assert!(rectangle_from_corners("12T 500000 5000000", "13T 500000 5000000").is_err());
    }

    // A square 10 km by 10 km in zone 12: 100 km2, patches of 100 m make 100 by 100 = 10,000
    // (the grid is cut on multiples of the patch size, so it may be a patch or two wider).
    #[test]
    fn the_summary_counts_area_patches_tiles_and_bytes() {
        let r = rectangle_from_corners("12T 520000 5000000", "12T 530000 5010000").unwrap();
        let s = summarize(
            &r,
            100.0,
            Want {
                elevation: true,
                land_cover: true,
                waterways: false,
                roads: true,
                lakes: true,
            },
        )
        .unwrap();
        assert!((s.area_km2 - 100.0).abs() < 0.01);
        assert!((10_000..=10_404).contains(&s.patches), "{}", s.patches);
        assert_eq!(s.utm_zone, 12);
        assert!(!s.south);
        assert_eq!(s.size_class, SizeClass::of(s.patches));
        // About 45.1 N and 110.8 W: inside one GLO-30 tile (W111) and one WorldCover tile (W111).
        assert_eq!((s.dem_tiles, s.worldcover_tiles), (1, 1));
        assert_eq!(
            s.estimated_bytes,
            DEM_TILE_TYPICAL_BYTES + WORLDCOVER_TILE_TYPICAL_BYTES
        );
        assert_eq!(s.estimated_download_text(), "about 130.0 MB");
        assert!(s.notes.iter().any(|n| n.contains("unknown size")));
    }

    // A box across -112 degrees touches two 1-degree DEM tiles, and stays inside one 3-degree
    // WorldCover tile (-114 to -111).
    #[test]
    fn a_box_across_a_degree_line_needs_two_dem_tiles() {
        let r = rectangle_from_corners("45.2, -112.1", "45.3, -111.9").unwrap();
        let s = summarize(
            &r,
            100.0,
            Want {
                elevation: true,
                land_cover: true,
                waterways: false,
                roads: false,
                lakes: false,
            },
        )
        .unwrap();
        assert_eq!((s.dem_tiles, s.worldcover_tiles), (2, 1));
        assert_eq!(s.estimated_download_text(), "about 160.0 MB");
    }

    #[test]
    fn small_patches_get_the_interpolation_note_and_nothing_fetched_means_zero_bytes() {
        let r = Region::centered(-114.0, 48.5, 2000.0, 2000.0).unwrap();
        let none = Want {
            elevation: false,
            land_cover: false,
            waterways: false,
            roads: false,
            lakes: false,
        };
        let s = summarize(&r, 10.0, none).unwrap();
        assert_eq!(s.estimated_bytes, 0);
        assert!(s.notes.is_empty());
        let s = summarize(
            &r,
            10.0,
            Want {
                elevation: true,
                ..none
            },
        )
        .unwrap();
        assert!(s.notes.iter().any(|n| n.contains("interpolated")));
    }
}
