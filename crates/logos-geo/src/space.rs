//! The NetLogo world seen from GIS space: the transformation, the coordinate system, patch and
//! turtle geometry, and the gis primitives that work on patches.

use geo::{Geometry, Intersects};

use crate::vector::{ShapeType, Value, VectorDataset};
use crate::{Crs, Envelope, Error, Raster, Result, Transformation};

/// The world's patch coordinates (`min-pxcor` and the others).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct World {
    pub min_pxcor: i32,
    pub max_pxcor: i32,
    pub min_pycor: i32,
    pub max_pycor: i32,
}

impl World {
    pub fn new(min_pxcor: i32, max_pxcor: i32, min_pycor: i32, max_pycor: i32) -> Self {
        Self {
            min_pxcor,
            max_pxcor,
            min_pycor,
            max_pycor,
        }
    }

    pub fn width(&self) -> usize {
        (self.max_pxcor - self.min_pxcor + 1) as usize
    }

    pub fn height(&self) -> usize {
        (self.max_pycor - self.min_pycor + 1) as usize
    }

    /// The world's edges in NetLogo coordinates: half a patch outside the outer patch centers.
    pub fn envelope(&self) -> Envelope {
        Envelope::new(
            self.min_pxcor as f64 - 0.5,
            self.max_pxcor as f64 + 0.5,
            self.min_pycor as f64 - 0.5,
            self.max_pycor as f64 + 0.5,
        )
    }

    /// Patches in the order `sort patches` gives: rows from the top, each left to right.
    pub fn patches(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        (self.min_pycor..=self.max_pycor)
            .rev()
            .flat_map(move |y| (self.min_pxcor..=self.max_pxcor).map(move |x| (x, y)))
    }

    fn contains_patch(&self, px: i32, py: i32) -> bool {
        (self.min_pxcor..=self.max_pxcor).contains(&px)
            && (self.min_pycor..=self.max_pycor).contains(&py)
    }
}

/// The gis extension's state for one model: the world, the transformation, the coordinate
/// system datasets are transformed into, and the coverage thresholds.
#[derive(Clone, Debug)]
pub struct GisSpace {
    pub world: World,
    pub transformation: Option<Transformation>,
    /// Set by `gis:load-coordinate-system` or `gis:set-coordinate-system`.
    pub crs: Option<Crs>,
    /// `gis:coverage-minimum-threshold`.
    pub coverage_minimum_threshold: f64,
    /// `gis:coverage-maximum-threshold`.
    pub coverage_maximum_threshold: f64,
}

impl GisSpace {
    pub fn new(world: World) -> Self {
        Self {
            world,
            transformation: None,
            crs: None,
            coverage_minimum_threshold: 0.1,
            coverage_maximum_threshold: 0.33,
        }
    }

    /// `gis:set-transformation`.
    pub fn set_transformation(&mut self, gis: Envelope, netlogo: Envelope) -> Result<()> {
        self.transformation = Some(Transformation::new(gis, netlogo)?);
        Ok(())
    }

    /// `gis:set-transformation-ds`.
    pub fn set_transformation_ds(&mut self, gis: Envelope, netlogo: Envelope) -> Result<()> {
        self.transformation = Some(Transformation::differential(gis, netlogo)?);
        Ok(())
    }

    /// `gis:set-world-envelope`: the GIS envelope onto the world's edges, one scale.
    pub fn set_world_envelope(&mut self, gis: Envelope) -> Result<()> {
        self.set_transformation(gis, self.world.envelope())
    }

    /// `gis:set-world-envelope-ds`.
    pub fn set_world_envelope_ds(&mut self, gis: Envelope) -> Result<()> {
        self.set_transformation_ds(gis, self.world.envelope())
    }

    pub fn transformation(&self) -> Result<&Transformation> {
        self.transformation.as_ref().ok_or_else(|| {
            Error::Invalid(
                "no transformation is set; use gis:set-world-envelope or gis:set-transformation"
                    .into(),
            )
        })
    }

    /// `gis:world-envelope`: the world's edges in GIS coordinates.
    pub fn world_envelope(&self) -> Result<Envelope> {
        Ok(self
            .transformation()?
            .envelope_to_gis(self.world.envelope()))
    }

    /// `gis:location-of`: the NetLogo point for a GIS point, or `None` (the empty list) when it
    /// lies outside the world's edges.
    pub fn location_of(&self, x: f64, y: f64) -> Result<Option<(f64, f64)>> {
        let (nx, ny) = self.transformation()?.to_netlogo(x, y);
        Ok(self.world.envelope().contains(nx, ny).then_some((nx, ny)))
    }

    /// `gis:project-lat-lon`: a latitude and longitude on WGS 84's ellipsoid, as
    /// `gis:project-lat-lon-from-ellipsoid` takes them.
    pub fn project_lat_lon(&self, lat: f64, lon: f64) -> Result<Option<(f64, f64)>> {
        self.project_lat_lon_from_ellipsoid(lat, lon, 6_378_137.0, 298.257_223_563)
    }

    /// `gis:project-lat-lon-from-ellipsoid`: a latitude and longitude in degrees on an ellipsoid
    /// (its radius and inverse flattening) through the coordinate system and the
    /// transformation; `None` outside the earth's ranges or the world. As the extension does it
    /// (research into its source: the facts, no code): into a projected system the point
    /// is projected on the system's own ellipsoid, whichever is given; into a geographic system
    /// on the same ellipsoid (the same radius and eccentricity) it is taken as it is; into a
    /// geographic system on another, it is turned into radians (times π/180) and back by the
    /// system's own angular unit, which moves it in the last digits when the WKT's degree is
    /// rounded.
    pub fn project_lat_lon_from_ellipsoid(
        &self,
        lat: f64,
        lon: f64,
        radius: f64,
        inverse_flattening: f64,
    ) -> Result<Option<(f64, f64)>> {
        if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
            return Ok(None);
        }
        let crs = self.crs.as_ref().ok_or_else(|| {
            Error::Invalid(
                "You must use gis:load-coordinate-system or gis:set-coordinate-system before \
                 you can project lat/lon pairs."
                    .into(),
            )
        })?;
        // The square of the eccentricity, from the inverse flattening (not a number for 0).
        let eccentricity = |rf: f64| 2.0 / rf - 1.0 / (rf * rf);
        let same = crs.ellipsoid().is_some_and(|(a, rf)| {
            a == radius && eccentricity(rf) == eccentricity(inverse_flattening)
        });
        let (x, y) = if !crs.is_geographic() {
            Crs::wgs84().transform(crs, lon, lat)?
        } else if same {
            (lon, lat)
        } else {
            let to_radians = std::f64::consts::PI / 180.0;
            let back = 1.0 / crs.angular_unit();
            ((lon * to_radians) * back, (lat * to_radians) * back)
        };
        self.location_of(x, y)
    }

    /// A patch's square in GIS coordinates.
    pub fn patch_envelope(&self, px: i32, py: i32) -> Result<Envelope> {
        let t = self.transformation()?;
        let (px, py) = (px as f64, py as f64);
        Ok(t.envelope_to_gis(Envelope::new(px - 0.5, px + 0.5, py - 0.5, py + 0.5)))
    }

    pub fn patch_geometry(&self, px: i32, py: i32) -> Result<Geometry<f64>> {
        Ok(Geometry::Polygon(self.patch_envelope(px, py)?.to_polygon()))
    }

    /// A turtle's point in GIS coordinates.
    pub fn turtle_geometry(&self, x: f64, y: f64) -> Result<Geometry<f64>> {
        let (gx, gy) = self.transformation()?.to_gis(x, y);
        Ok(Geometry::Point(geo::Point::new(gx, gy)))
    }

    /// A link's segment in GIS coordinates.
    pub fn link_geometry(&self, from: (f64, f64), to: (f64, f64)) -> Result<Geometry<f64>> {
        let t = self.transformation()?;
        let a = t.to_gis(from.0, from.1);
        let b = t.to_gis(to.0, to.1);
        Ok(Geometry::LineString(geo::LineString::from(vec![a, b])))
    }

    /// `gis:intersecting patches <data>`: the patches whose square meets the geometry (edges
    /// included), in `sort patches` order.
    pub fn intersecting_patches(&self, geometry: &Geometry<f64>) -> Result<Vec<(i32, i32)>> {
        let area = self
            .transformation()?
            .envelope_to_netlogo(Envelope::of(geometry));
        if area.is_empty() {
            return Ok(Vec::new());
        }
        let (x0, x1) = (
            (area.min_x + 0.5).floor() as i32 - 1,
            (area.max_x + 0.5).floor() as i32 + 1,
        );
        let (y0, y1) = (
            (area.min_y + 0.5).floor() as i32 - 1,
            (area.max_y + 0.5).floor() as i32 + 1,
        );
        let mut out = Vec::new();
        for py in (y0..=y1).rev() {
            for px in x0..=x1 {
                if self.world.contains_patch(px, py)
                    && self.patch_geometry(px, py)?.intersects(geometry)
                {
                    out.push((px, py));
                }
            }
        }
        Ok(out)
    }

    /// `gis:intersecting patches <dataset>`: the patches that meet any feature, in
    /// `sort patches` order.
    pub fn patches_intersecting_dataset(&self, dataset: &VectorDataset) -> Result<Vec<(i32, i32)>> {
        // Keyed by (-pycor, pxcor), so the set's order is `sort patches` order.
        let mut hit = std::collections::BTreeSet::new();
        for f in &dataset.features {
            for (x, y) in self.intersecting_patches(&f.geometry)? {
                hit.insert((-y, x));
            }
        }
        Ok(hit.into_iter().map(|(y, x)| (x, -y)).collect())
    }

    /// `gis:apply-coverage`: each patch's value from the polygons covering it, in `sort patches`
    /// order, as NetLogo 7.0.4's gis extension computes it. The patch is sampled at a 10 by 10
    /// grid of points that includes its corners and edges. When the share of points inside any
    /// polygon is more than the minimum threshold, the patch takes the value of the polygon
    /// holding the most points (the first such polygon on a tie), whether the property is a
    /// number or text; otherwise NaN. The maximum threshold doesn't change the result.
    pub fn apply_coverage(&self, dataset: &VectorDataset, property: &str) -> Result<Vec<Value>> {
        const SIDE: usize = 10;
        if dataset.shape_type != ShapeType::Polygon {
            return Err(Error::Invalid(
                "gis:apply-coverage needs a polygon dataset".into(),
            ));
        }
        let column = dataset
            .property_index(property)
            .ok_or_else(|| Error::Invalid(format!("the dataset has no property {property}")))?;
        let mut out = Vec::with_capacity(self.world.width() * self.world.height());
        for (px, py) in self.world.patches() {
            let square = self.patch_envelope(px, py)?;
            let candidates = dataset.index().candidates(square);
            let mut counts = vec![0usize; candidates.len()];
            let mut covered = 0usize;
            for a in 0..SIDE {
                for b in 0..SIDE {
                    let t = |i: usize| i as f64 / (SIDE - 1) as f64;
                    let point = geo::Point::new(
                        square.min_x + t(a) * square.width(),
                        square.min_y + t(b) * square.height(),
                    );
                    let mut inside = false;
                    for (n, &k) in candidates.iter().enumerate() {
                        if dataset.features[k].geometry.intersects(&point) {
                            counts[n] += 1;
                            inside = true;
                        }
                    }
                    covered += inside as usize;
                }
            }
            let mut best: Option<usize> = None;
            for (n, &c) in counts.iter().enumerate() {
                if c > 0 && best.is_none_or(|b| c > counts[b]) {
                    best = Some(n);
                }
            }
            let share = covered as f64 / (SIDE * SIDE) as f64;
            out.push(match best {
                Some(n) if share > self.coverage_minimum_threshold => dataset.features
                    [candidates[n]]
                    .property(column)
                    .unwrap_or(Value::Missing),
                _ => Value::Number(f64::NAN),
            });
        }
        Ok(out)
    }

    /// `gis:apply-raster`: the raster resampled onto the patch grid (as `gis:resample` with the
    /// raster's sampling method), in `sort patches` order. NetLogo 7.0.4's gis extension
    /// stretches patch rows and leaves the bottom row unchanged; this
    /// resamples correctly instead.
    pub fn apply_raster(&self, raster: &Raster) -> Result<Vec<f64>> {
        let grid = raster.resample(
            self.world_envelope()?,
            self.world.width(),
            self.world.height(),
            raster.sampling_method,
        )?;
        Ok(grid.values)
    }

    /// `gis:raster-sample` for a patch: the mean of the cells the patch's square overlaps.
    pub fn raster_sample_patch(&self, raster: &Raster, px: i32, py: i32) -> Result<f64> {
        Ok(raster.sample_area(self.patch_envelope(px, py)?))
    }

    /// `gis:raster-sample` for a turtle or a NetLogo point.
    pub fn raster_sample_point(&self, raster: &Raster, x: f64, y: f64) -> Result<f64> {
        let (gx, gy) = self.transformation()?.to_gis(x, y);
        Ok(raster.sample(gx, gy, raster.sampling_method))
    }
}

/// The area of a geometry's polygons inside an axis-aligned rectangle; 0 for points and lines.
pub fn covered_area(geometry: &Geometry<f64>, rect: Envelope) -> f64 {
    let polygon = |p: &geo::Polygon<f64>| {
        let outer = clipped_ring_area(p.exterior(), rect);
        let holes: f64 = p
            .interiors()
            .iter()
            .map(|h| clipped_ring_area(h, rect))
            .sum();
        (outer - holes).max(0.0)
    };
    match geometry {
        Geometry::Polygon(p) => polygon(p),
        Geometry::MultiPolygon(m) => m.iter().map(polygon).sum(),
        Geometry::Rect(r) => polygon(&r.to_polygon()),
        Geometry::Triangle(t) => polygon(&t.to_polygon()),
        Geometry::GeometryCollection(c) => c.iter().map(|g| covered_area(g, rect)).sum(),
        _ => 0.0,
    }
}

/// The area of a ring clipped to a rectangle (Sutherland-Hodgman against each edge).
fn clipped_ring_area(ring: &geo::LineString<f64>, rect: Envelope) -> f64 {
    let mut pts: Vec<(f64, f64)> = ring.coords().map(|c| (c.x, c.y)).collect();
    if pts.len() > 1 && pts.first() == pts.last() {
        pts.pop();
    }
    // Each edge: which side is kept, and where a segment crosses it.
    type Inside = fn((f64, f64), f64) -> bool;
    type Cross = fn((f64, f64), (f64, f64), f64) -> (f64, f64);
    let at_x: Cross = |a, b, x| (x, a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0));
    let at_y: Cross = |a, b, y| (a.0 + (b.0 - a.0) * (y - a.1) / (b.1 - a.1), y);
    let edges: [(Inside, Cross, f64); 4] = [
        (|p, v| p.0 >= v, at_x, rect.min_x),
        (|p, v| p.0 <= v, at_x, rect.max_x),
        (|p, v| p.1 >= v, at_y, rect.min_y),
        (|p, v| p.1 <= v, at_y, rect.max_y),
    ];
    for (inside, cross, v) in edges {
        if pts.is_empty() {
            return 0.0;
        }
        let mut next = Vec::with_capacity(pts.len() + 4);
        for i in 0..pts.len() {
            let a = pts[i];
            let b = pts[(i + 1) % pts.len()];
            match (inside(a, v), inside(b, v)) {
                (true, true) => next.push(b),
                (true, false) => next.push(cross(a, b, v)),
                (false, true) => {
                    next.push(cross(a, b, v));
                    next.push(b);
                }
                (false, false) => {}
            }
        }
        pts = next;
    }
    let mut twice = 0.0;
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        twice += a.0 * b.1 - b.0 * a.1;
    }
    (twice / 2.0).abs()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vector::Feature;

    fn space() -> GisSpace {
        // 4 by 3 patches; GIS [0 400 0 300] maps one patch to 100 by 100.
        let mut s = GisSpace::new(World::new(-2, 1, -1, 1));
        s.set_world_envelope(Envelope::new(0.0, 400.0, 0.0, 300.0))
            .unwrap();
        s
    }

    fn rect(x0: f64, x1: f64, y0: f64, y1: f64) -> Geometry<f64> {
        Geometry::Polygon(Envelope::new(x0, x1, y0, y1).to_polygon())
    }

    #[test]
    fn patches_locations_and_order() {
        let s = space();
        let order: Vec<(i32, i32)> = s.world.patches().take(5).collect();
        assert_eq!(order, vec![(-2, 1), (-1, 1), (0, 1), (1, 1), (-2, 0)]);
        assert_eq!(
            s.patch_envelope(-2, -1).unwrap().to_list(),
            [0.0, 100.0, 0.0, 100.0]
        );
        assert_eq!(
            s.world_envelope().unwrap().to_list(),
            [0.0, 400.0, 0.0, 300.0]
        );
        assert_eq!(s.location_of(50.0, 50.0).unwrap(), Some((-2.0, -1.0)));
        assert_eq!(s.location_of(400.0, 300.0).unwrap(), Some((1.5, 1.5)));
        assert_eq!(s.location_of(401.0, 300.0).unwrap(), None);
        assert!(GisSpace::new(s.world).location_of(0.0, 0.0).is_err());
        assert!(s.project_lat_lon(45.0, 15.0).is_err());
    }

    #[test]
    fn project_lat_lon_goes_through_the_coordinate_system() {
        let mut s = GisSpace::new(World::new(-10, 10, -10, 10));
        s.crs = Some(Crs::from_proj_string("+proj=utm +zone=33 +datum=WGS84").unwrap());
        let center = Crs::wgs84()
            .transform(s.crs.as_ref().unwrap(), 15.0, 45.0)
            .unwrap();
        s.set_world_envelope(Envelope::new(
            center.0 - 10_500.0,
            center.0 + 10_500.0,
            center.1 - 10_500.0,
            center.1 + 10_500.0,
        ))
        .unwrap();
        let p = s.project_lat_lon(45.0, 15.0).unwrap().unwrap();
        assert!(p.0.abs() < 1e-9 && p.1.abs() < 1e-9, "{p:?}");
        assert_eq!(s.project_lat_lon(46.0, 15.0).unwrap(), None);
    }

    #[test]
    fn intersecting_patches_include_touching_ones() {
        let s = space();
        // Inside patch (-1, 0) only.
        assert_eq!(
            s.intersecting_patches(&rect(110.0, 190.0, 110.0, 190.0))
                .unwrap(),
            vec![(-1, 0)]
        );
        // Touches the edge between (-1, 0) and (0, 0).
        assert_eq!(
            s.intersecting_patches(&rect(150.0, 200.0, 150.0, 160.0))
                .unwrap(),
            vec![(-1, 0), (0, 0)]
        );
        let line = Geometry::LineString(geo::LineString::from(vec![(10.0, 10.0), (390.0, 10.0)]));
        assert_eq!(s.intersecting_patches(&line).unwrap().len(), 4);
    }

    #[test]
    fn clipped_areas() {
        let r = Envelope::new(0.0, 10.0, 0.0, 10.0);
        assert_eq!(covered_area(&rect(5.0, 15.0, -5.0, 5.0), r), 25.0);
        assert_eq!(covered_area(&rect(20.0, 30.0, 0.0, 10.0), r), 0.0);
        let triangle = Geometry::Polygon(geo::Polygon::new(
            geo::LineString::from(vec![(-10.0, 0.0), (20.0, 0.0), (-10.0, 30.0)]),
            vec![],
        ));
        // The part of the rectangle below x + y = 20: all of it.
        assert_eq!(covered_area(&triangle, r), 100.0);
        let with_hole = Geometry::Polygon(geo::Polygon::new(
            geo::LineString::from(vec![(-5.0, -5.0), (15.0, -5.0), (15.0, 15.0), (-5.0, 15.0)]),
            vec![geo::LineString::from(vec![
                (2.0, 2.0),
                (4.0, 2.0),
                (4.0, 4.0),
                (2.0, 4.0),
            ])],
        ));
        assert_eq!(covered_area(&with_hole, r), 96.0);
    }

    #[test]
    fn coverage_counts_sample_points() {
        let s = space();
        let features = vec![
            // Covers the left column of patches and half of the next column.
            Feature::new(
                rect(0.0, 150.0, 0.0, 300.0),
                vec![Value::Number(10.0), Value::Text("farm".into())],
            ),
            Feature::new(
                rect(150.0, 205.0, 0.0, 300.0),
                vec![Value::Number(20.0), Value::Text("forest".into())],
            ),
        ];
        let d = VectorDataset::new(
            ShapeType::Polygon,
            vec!["ID".into(), "ZONE".into()],
            features,
            None,
        );
        let ids = s.apply_coverage(&d, "ID").unwrap();
        // Top row. Patch -2: all farm. Patch -1: 50 points each, and a tie keeps the first
        // polygon; numbers aren't averaged. Patch 0: only its left edge, 10 points of 100, which
        // isn't more than the 0.1 threshold. Patch 1: nothing.
        assert_eq!(ids[0], Value::Number(10.0));
        assert_eq!(ids[1], Value::Number(10.0));
        assert!(matches!(ids[2], Value::Number(n) if n.is_nan()));
        assert!(matches!(ids[3], Value::Number(n) if n.is_nan()));
        let zones = s.apply_coverage(&d, "zone").unwrap();
        assert_eq!(zones[1], Value::Text("farm".into()));
        let mut low = s.clone();
        low.coverage_minimum_threshold = 0.05;
        assert_eq!(
            low.apply_coverage(&d, "ID").unwrap()[2],
            Value::Number(20.0)
        );
        assert_eq!(s.coverage_maximum_threshold, 0.33);
    }

    #[test]
    fn rasters_on_patches() {
        let s = space();
        // 8 by 6 cells of 50: four cells per patch.
        let values = (0..48).map(|i| i as f64).collect();
        let mut r =
            Raster::from_values(8, 6, Envelope::new(0.0, 400.0, 0.0, 300.0), values).unwrap();
        // Patch (-2, 1) overlaps cells 0, 1, 8 and 9, whatever the method.
        assert_eq!(s.raster_sample_patch(&r, -2, 1).unwrap(), 4.5);
        // (-1.9, 0.9) is GIS (60, 240), in cell (1, 1).
        assert_eq!(s.raster_sample_point(&r, -1.9, 0.9).unwrap(), 9.0);
        r.sampling_method = crate::SamplingMethod::Bilinear;
        assert_eq!(s.raster_sample_patch(&r, -2, 1).unwrap(), 4.5);
        // Row 1 (9, 10) weighs 0.2 and row 0 (1, 2) weighs 0.8; column 1 weighs 0.8 in each.
        let v = s.raster_sample_point(&r, -1.9, 0.9).unwrap();
        assert!((v - 2.8).abs() < 1e-6, "{v}");
        let applied = s.apply_raster(&r).unwrap();
        assert_eq!(applied.len(), 12);
        assert_eq!(applied[0], 4.5);
    }
}
