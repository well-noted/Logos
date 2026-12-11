//! The area's outline and what it makes of a world: UTM zone, area, patch counts and the
//! NetLogo size classes.

use crate::{Crs, Envelope, Error, Result};

/// NetLogo's size classes by patch count: up to 250,000 runs well, up to
/// 1 million is slow, above that is too large for NetLogo.
pub const RUNS_WELL_MAX: u64 = 250_000;
pub const SLOW_MAX: u64 = 1_000_000;
/// The most patches a world made from a picked area may have. Four times what NetLogo can
/// hold: past it the picker refuses and says to pick a smaller area or larger patches, instead of
/// working out the area patch by patch.
pub const MOST_PATCHES: u64 = 4_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeClass {
    RunsWell,
    Slow,
    TooLarge,
}

impl SizeClass {
    pub fn of(patches: u64) -> SizeClass {
        if patches <= RUNS_WELL_MAX {
            SizeClass::RunsWell
        } else if patches <= SLOW_MAX {
            SizeClass::Slow
        } else {
            SizeClass::TooLarge
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            SizeClass::RunsWell => "runs well",
            SizeClass::Slow => "slow",
            SizeClass::TooLarge => "too large",
        }
    }
}

/// The area, as a closed ring of (longitude, latitude) in degrees on WGS 84.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    ring: Vec<(f64, f64)>,
    /// A zone to lay the grid in instead of the one at the box's center: a model's own grid
    /// near a zone edge must come back in the zone it was made in.
    zone: Option<(u8, bool)>,
}

const WGS84_A: f64 = 6_378_137.0;
const WGS84_F: f64 = 1.0 / 298.257_223_563;

impl Region {
    /// A rectangle given by its west, south, east and north edges.
    pub fn rectangle(west: f64, south: f64, east: f64, north: f64) -> Result<Region> {
        if !(west < east && south < north) {
            return Err(Error::Invalid(
                "a rectangle needs west < east and south < north".into(),
            ));
        }
        Region::polygon(vec![
            (west, south),
            (east, south),
            (east, north),
            (west, north),
        ])
    }

    /// A polygon; the ring is closed if it isn't.
    pub fn polygon(mut ring: Vec<(f64, f64)>) -> Result<Region> {
        if ring.len() >= 2 && ring.first() == ring.last() {
            ring.pop();
        }
        if ring.len() < 3 {
            return Err(Error::Invalid("a polygon needs three corners".into()));
        }
        for &(x, y) in &ring {
            if !(-180.0..=180.0).contains(&x) || !(-85.0..=85.0).contains(&y) {
                return Err(Error::Invalid(format!(
                    "({x}, {y}) is outside longitude -180 to 180 and latitude -85 to 85"
                )));
            }
        }
        ring.push(ring[0]);
        Ok(Region { ring, zone: None })
    }

    /// A circle of `radius_m` meters around a point, as a 72-sided polygon whose corners are
    /// on the ground at that distance (the direct problem on a sphere of the WGS 84 mean
    /// radius: within 0.5 percent of the ellipsoid's answer).
    pub fn circle(lon: f64, lat: f64, radius_m: f64) -> Result<Region> {
        if radius_m.is_nan() || radius_m <= 0.0 {
            return Err(Error::Invalid("a circle needs a radius".into()));
        }
        let r = WGS84_A * (1.0 - WGS84_F / 3.0);
        let d = radius_m / r;
        let (phi1, lam1) = (lat.to_radians(), lon.to_radians());
        let ring = (0..72)
            .map(|i| {
                let brg = (i as f64) * std::f64::consts::TAU / 72.0;
                use logos_landscape::strict::{asin, atan2, cos, sin};
                let phi2 = asin(sin(phi1) * cos(d) + cos(phi1) * sin(d) * cos(brg));
                let lam2 = lam1
                    + atan2(
                        sin(brg) * sin(d) * cos(phi1),
                        cos(d) - sin(phi1) * sin(phi2),
                    );
                (
                    (lam2.to_degrees() + 540.0).rem_euclid(360.0) - 180.0,
                    phi2.to_degrees(),
                )
            })
            .collect();
        Region::polygon(ring)
    }

    /// A rectangle `width_m` wide and `height_m` tall centered on a point, square on the
    /// ground in the point's UTM zone.
    pub fn centered(lon: f64, lat: f64, width_m: f64, height_m: f64) -> Result<Region> {
        if width_m.is_nan() || height_m.is_nan() || width_m <= 0.0 || height_m <= 0.0 {
            return Err(Error::Invalid("a size must be above zero".into()));
        }
        let utm = utm_crs(utm_zone(lon), lat < 0.0)?;
        let wgs = Crs::wgs84();
        let (cx, cy) = wgs.transform(&utm, lon, lat)?;
        let mut ring = Vec::new();
        for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            ring.push(utm.transform(&wgs, cx + dx * width_m / 2.0, cy + dy * height_m / 2.0)?);
        }
        Region::polygon(ring)
    }

    /// The rectangle `[min_x, max_x, min_y, max_y]` of a UTM zone's grid, in meters: the area
    /// of a world that already exists. Its corners are taken a hair inside, so rounding cannot
    /// move the grid's corner down a patch, and the grid is laid in that zone.
    pub fn in_utm_grid(zone: u8, south: bool, envelope: [f64; 4]) -> Result<Region> {
        let (utm, wgs) = (utm_crs(zone, south)?, Crs::wgs84());
        let hair = 0.01;
        let [x0, x1, y0, y1] = envelope;
        let mut ring = Vec::new();
        for (x, y) in [
            (x0 + hair, y0 + hair),
            (x1 - hair, y0 + hair),
            (x1 - hair, y1 - hair),
            (x0 + hair, y1 - hair),
        ] {
            ring.push(utm.transform(&wgs, x, y)?);
        }
        let mut region = Region::polygon(ring)?;
        region.zone = Some((zone, south));
        Ok(region)
    }

    /// The outline, closed (first corner repeated at the end).
    pub fn outline(&self) -> &[(f64, f64)] {
        &self.ring
    }

    /// The outline's bounding box in degrees.
    pub fn bbox(&self) -> Envelope {
        let mut e = Envelope::empty();
        for &(x, y) in &self.ring {
            e.min_x = e.min_x.min(x);
            e.max_x = e.max_x.max(x);
            e.min_y = e.min_y.min(y);
            e.max_y = e.max_y.max(y);
        }
        e
    }

    /// The UTM zone (1 to 60) at the bounding box's center, and whether it is southern.
    pub fn utm_zone(&self) -> (u8, bool) {
        if let Some(z) = self.zone {
            return z;
        }
        let (cx, cy) = self.bbox().center();
        (utm_zone(cx), cy < 0.0)
    }

    pub fn utm_crs(&self) -> Result<Crs> {
        let (zone, south) = self.utm_zone();
        utm_crs(zone, south)
    }

    /// The outline in the area's UTM zone, in meters.
    pub fn projected_outline(&self) -> Result<Vec<(f64, f64)>> {
        let (utm, wgs) = (self.utm_crs()?, Crs::wgs84());
        self.ring
            .iter()
            .map(|&(x, y)| wgs.transform(&utm, x, y))
            .collect()
    }

    /// The outline's area in square meters, from its shape in UTM (the zone's scale error is
    /// under 0.04 percent near its central meridian and grows to 0.1 percent at 3 degrees
    /// from it).
    pub fn area_m2(&self) -> Result<f64> {
        Ok(shoelace(&self.projected_outline()?).abs())
    }

    /// The patch grid that covers the outline's bounding box in UTM at `patch_size_m` meters.
    pub fn patch_grid(&self, patch_size_m: f64) -> Result<PatchGrid> {
        if patch_size_m.is_nan() || patch_size_m <= 0.0 {
            return Err(Error::Invalid("a patch size must be above zero".into()));
        }
        let pts = self.projected_outline()?;
        let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for &(x, y) in &pts {
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
        }
        // Snap the corner down to a multiple of the patch size, so two worlds of one size
        // made over neighboring areas line up.
        let min_x = (x0 / patch_size_m).floor() * patch_size_m;
        let min_y = (y0 / patch_size_m).floor() * patch_size_m;
        let width = (((x1 - min_x) / patch_size_m).ceil() as u64).max(1);
        let height = (((y1 - min_y) / patch_size_m).ceil() as u64).max(1);
        if width.saturating_mul(height) > MOST_PATCHES {
            return Err(Error::Invalid(format!(
                "that is {width} by {height} patches, more than the {MOST_PATCHES} Logos makes a world of. Pick a smaller area or bigger patches"
            )));
        }
        let (zone, south) = self.utm_zone();
        Ok(PatchGrid {
            zone,
            south,
            patch_size_m,
            width,
            height,
            envelope: Envelope::new(
                min_x,
                min_x + width as f64 * patch_size_m,
                min_y,
                min_y + height as f64 * patch_size_m,
            ),
            outline: pts,
        })
    }

    /// The smallest whole-meter patch size whose grid has no more than `target_patches`
    /// patches.
    pub fn patch_size_for_target(&self, target_patches: u64) -> Result<f64> {
        if target_patches == 0 {
            return Err(Error::Invalid("a target needs at least one patch".into()));
        }
        let mut size = (self.area_m2()? / target_patches as f64)
            .sqrt()
            .floor()
            .max(1.0);
        while self.patch_grid(size)?.patch_count() > target_patches {
            size += 1.0;
        }
        Ok(size)
    }
}

/// A world's grid: a rectangle of patches in UTM over a region.
#[derive(Clone, Debug, PartialEq)]
pub struct PatchGrid {
    pub zone: u8,
    pub south: bool,
    pub patch_size_m: f64,
    pub width: u64,
    pub height: u64,
    /// In UTM meters; `min_x` and `min_y` are multiples of the patch size.
    pub envelope: Envelope,
    /// The region's outline in UTM meters, closed.
    pub outline: Vec<(f64, f64)>,
}

impl PatchGrid {
    /// Patches in the whole rectangle: what NetLogo's world holds.
    pub fn patch_count(&self) -> u64 {
        self.width * self.height
    }

    pub fn size_class(&self) -> SizeClass {
        SizeClass::of(self.patch_count())
    }

    pub fn crs(&self) -> Result<Crs> {
        utm_crs(self.zone, self.south)
    }

    /// Whether the patch's center is inside the outline.
    pub fn inside(&self, col: u64, row: u64) -> bool {
        let x = self.envelope.min_x + (col as f64 + 0.5) * self.patch_size_m;
        let y = self.envelope.max_y - (row as f64 + 0.5) * self.patch_size_m;
        point_in_ring(&self.outline, x, y)
    }

    /// Patches whose centers are inside the outline.
    pub fn inside_count(&self) -> u64 {
        let mut n = 0;
        for row in 0..self.height {
            for col in 0..self.width {
                n += self.inside(col, row) as u64;
            }
        }
        n
    }
}

pub fn utm_zone(lon: f64) -> u8 {
    (((lon + 180.0) / 6.0).floor() as i64).clamp(0, 59) as u8 + 1
}

pub fn utm_crs(zone: u8, south: bool) -> Result<Crs> {
    Crs::from_proj_string(&format!(
        "+proj=utm +zone={zone}{} +datum=WGS84 +units=m +no_defs",
        if south { " +south" } else { "" }
    ))
}

/// The ESRI WKT of WGS 84 UTM, as the `.prj` file beside a grid carries it.
pub fn utm_wkt(zone: u8, south: bool) -> String {
    format!(
        "PROJCS[\"WGS_1984_UTM_Zone_{zone}{h}\",GEOGCS[\"GCS_WGS_1984\",DATUM[\"D_WGS_1984\",\
SPHEROID[\"WGS_1984\",6378137.0,298.257223563]],PRIMEM[\"Greenwich\",0.0],\
UNIT[\"Degree\",0.0174532925199433]],PROJECTION[\"Transverse_Mercator\"],\
PARAMETER[\"False_Easting\",500000.0],PARAMETER[\"False_Northing\",{fnorth}],\
PARAMETER[\"Central_Meridian\",{cm:.1}],PARAMETER[\"Scale_Factor\",0.9996],\
PARAMETER[\"Latitude_Of_Origin\",0.0],UNIT[\"Meter\",1.0]]",
        h = if south { "S" } else { "N" },
        fnorth = if south { "10000000.0" } else { "0.0" },
        cm = zone as f64 * 6.0 - 183.0,
    )
}

fn shoelace(p: &[(f64, f64)]) -> f64 {
    p.windows(2)
        .map(|w| w[0].0 * w[1].1 - w[1].0 * w[0].1)
        .sum::<f64>()
        / 2.0
}

fn point_in_ring(ring: &[(f64, f64)], x: f64, y: f64) -> bool {
    let mut inside = false;
    for w in ring.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        if (y0 > y) != (y1 > y) && x < (x1 - x0) * (y - y0) / (y1 - y0) + x0 {
            inside = !inside;
        }
    }
    inside
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zones_and_hemispheres() {
        assert_eq!(utm_zone(-180.0), 1);
        assert_eq!(utm_zone(3.0), 31);
        assert_eq!(utm_zone(180.0), 60);
        let r = Region::rectangle(-0.3, -34.2, -0.1, -34.0).unwrap();
        assert_eq!(r.utm_zone(), (30, true));
    }

    #[test]
    fn a_degree_rectangle_has_the_area_geodesy_gives() {
        // 0.1 x 0.1 degrees at 38 N: 8.76 km east-west by 11.07 km north-south, about 97 km2.
        let r = Region::rectangle(-0.35, 38.0, -0.25, 38.1).unwrap();
        let km2 = r.area_m2().unwrap() / 1e6;
        assert!((km2 - 97.0).abs() < 1.5, "{km2}");
    }

    #[test]
    fn circles_have_their_radius_and_area() {
        let r = Region::circle(10.0, 45.0, 5000.0).unwrap();
        let km2 = r.area_m2().unwrap() / 1e6;
        // A 72-gon inscribed in a 5 km circle: 0.9983 of pi r^2 = 78.4 km2.
        assert!((km2 - 78.4).abs() < 0.6, "{km2}");
    }

    #[test]
    fn centered_regions_are_the_size_asked() {
        let r = Region::centered(-0.3, 38.7, 30_000.0, 20_000.0).unwrap();
        let km2 = r.area_m2().unwrap() / 1e6;
        assert!((km2 - 600.0).abs() < 1.0, "{km2}");
    }

    #[test]
    fn patch_counts_and_size_bands() {
        let r = Region::centered(-0.3, 38.7, 30_000.0, 30_000.0).unwrap();
        let g = r.patch_grid(30.0).unwrap();
        // About 1000 x 1000; snapping the corner to a multiple of 30 m can add one patch
        // along an edge, and the rectangle is a little skewed against the grid.
        assert!((1000..=1004).contains(&g.width), "{}", g.width);
        assert_eq!(g.size_class(), SizeClass::TooLarge);
        assert_eq!(g.envelope.min_x % 30.0, 0.0);
        assert_eq!(r.patch_grid(60.0).unwrap().size_class(), SizeClass::Slow);
        assert_eq!(
            r.patch_grid(100.0).unwrap().size_class(),
            SizeClass::RunsWell
        );
        assert_eq!(SizeClass::of(250_000), SizeClass::RunsWell);
        assert_eq!(SizeClass::of(250_001), SizeClass::Slow);
        assert_eq!(SizeClass::of(1_000_000), SizeClass::Slow);
        assert_eq!(SizeClass::of(1_000_001), SizeClass::TooLarge);
    }

    #[test]
    fn a_target_count_picks_the_patch_size() {
        let r = Region::centered(-0.3, 38.7, 30_000.0, 30_000.0).unwrap();
        let s = r.patch_size_for_target(250_000).unwrap();
        assert!(r.patch_grid(s).unwrap().patch_count() <= 250_000);
        assert!(r.patch_grid(s - 1.0).unwrap().patch_count() > 250_000);
    }

    #[test]
    fn a_circles_grid_has_pi_over_four_of_its_rectangle_inside() {
        let r = Region::circle(10.0, 45.0, 3000.0).unwrap();
        let g = r.patch_grid(100.0).unwrap();
        let ratio = g.inside_count() as f64 / g.patch_count() as f64;
        assert!(
            (ratio - std::f64::consts::FRAC_PI_4).abs() < 0.05,
            "{ratio}"
        );
    }

    #[test]
    fn utm_wkt_parses_and_matches_the_proj_string() {
        for (zone, south) in [(30, false), (19, true)] {
            let c = Crs::from_wkt(&utm_wkt(zone, south)).unwrap();
            let u = utm_crs(zone, south).unwrap();
            let lon = zone as f64 * 6.0 - 183.0 + 1.0;
            let lat = if south { -20.0 } else { 40.0 };
            let (x1, y1) = Crs::wgs84().transform(&c, lon, lat).unwrap();
            let (x2, y2) = Crs::wgs84().transform(&u, lon, lat).unwrap();
            assert!((x1 - x2).abs() < 0.01 && (y1 - y2).abs() < 0.01);
        }
    }

    #[test]
    fn bad_input_is_refused() {
        assert!(Region::rectangle(1.0, 0.0, 0.0, 1.0).is_err());
        assert!(Region::polygon(vec![(0.0, 0.0), (1.0, 1.0)]).is_err());
        assert!(Region::circle(0.0, 0.0, 0.0).is_err());
        assert!(Region::rectangle(0.0, 80.0, 1.0, 89.0).is_err());
    }
}
