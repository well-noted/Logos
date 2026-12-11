//! Vector datasets: features with a geometry and properties, and the gis extension's queries on
//! them.

use std::sync::{OnceLock, RwLock};

use geo::{Centroid, Geometry, Intersects, Relate};

use crate::index::SpatialIndex;
use crate::{Crs, Envelope, Error, Result};

/// A property value. Numeric fields read as numbers and character fields as text.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Number(f64),
    Text(String),
    Bool(bool),
    /// An empty field.
    Missing,
}

impl Value {
    pub fn as_number(&self) -> Option<f64> {
        match self {
            Value::Number(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_text(&self) -> Option<&str> {
        match self {
            Value::Text(s) => Some(s),
            _ => None,
        }
    }
}

/// A polygon feature cut into triangles, for random points inside it
/// (`gis:random-point-inside`, `gis:create-turtles-inside-polygon`). As the extension draws
/// (research into its source: the facts, no code): one draw picks a triangle, weighted
/// by its area, and two more place the point in it, folded back into the triangle when they
/// fall outside. The extension's triangles come from the Tinfour library's triangulation, these
/// from the earcut algorithm: the points are as uniform and the draws as many, but a seed gives
/// other points than NetLogo's.
#[derive(Clone, Debug)]
pub struct Triangles {
    corners: Vec<[geo::Coord<f64>; 3]>,
    /// The areas added up, triangle by triangle.
    cumulative: Vec<f64>,
    total: f64,
}

impl Triangles {
    /// The triangles of a polygon or multipolygon; `None` when it has no area.
    pub fn of(geometry: &Geometry<f64>) -> Option<Triangles> {
        use geo::{Area, TriangulateEarcut};
        let polygons: Vec<&geo::Polygon<f64>> = match geometry {
            Geometry::Polygon(p) => vec![p],
            Geometry::MultiPolygon(m) => m.iter().collect(),
            _ => return None,
        };
        let mut corners = Vec::new();
        let mut cumulative = Vec::new();
        let mut total = 0.0;
        for p in polygons {
            for t in p.earcut_triangles() {
                total += t.unsigned_area();
                cumulative.push(total);
                corners.push([t.v1(), t.v2(), t.v3()]);
            }
        }
        (total > 0.0).then_some(Triangles {
            corners,
            cumulative,
            total,
        })
    }

    /// A point inside, from three draws of `next` (numbers in [0, 1)).
    pub fn random_point(&self, mut next: impl FnMut() -> f64) -> (f64, f64) {
        let r = next() * self.total;
        let i = self
            .cumulative
            .partition_point(|&c| c <= r)
            .min(self.corners.len() - 1);
        let [a, b, c] = self.corners[i];
        let (mut wb, mut wc) = (next(), next());
        if wb + wc > 1.0 {
            wb = 1.0 - wb;
            wc = 1.0 - wc;
        }
        let (bx, by) = (wb * (b.x - a.x), wb * (b.y - a.y));
        let (cx, cy) = (wc * (c.x - a.x), wc * (c.y - a.y));
        (bx + cx + a.x, by + cy + a.y)
    }
}

/// `gis:shape-type-of`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeType {
    Point,
    Line,
    Polygon,
}

impl ShapeType {
    /// The name `gis:shape-type-of` reports.
    pub fn name(self) -> &'static str {
        match self {
            ShapeType::Point => "POINT",
            ShapeType::Line => "LINE",
            ShapeType::Polygon => "POLYGON",
        }
    }
}

/// One feature: its geometry and its property values, in the dataset's property order. The
/// values can change (`gis:set-property-value`), as the extension's features can, and every
/// holder of the dataset sees the change.
#[derive(Debug)]
pub struct Feature {
    pub geometry: Geometry<f64>,
    properties: RwLock<Vec<Value>>,
}

impl Feature {
    pub fn new(geometry: Geometry<f64>, properties: Vec<Value>) -> Feature {
        Feature {
            geometry,
            properties: RwLock::new(properties),
        }
    }

    /// The value in a column of the dataset's properties.
    pub fn property(&self, column: usize) -> Option<Value> {
        self.read().get(column).cloned()
    }

    /// All its values, in the dataset's property order.
    pub fn properties(&self) -> Vec<Value> {
        self.read().clone()
    }

    /// `gis:set-property-value`: the value in a column.
    pub fn set_property(&self, column: usize, value: Value) {
        let mut values = self.properties.write().unwrap_or_else(|e| e.into_inner());
        if let Some(v) = values.get_mut(column) {
            *v = value;
        }
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, Vec<Value>> {
        self.properties.read().unwrap_or_else(|e| e.into_inner())
    }
}

impl Clone for Feature {
    fn clone(&self) -> Self {
        Feature::new(self.geometry.clone(), self.properties())
    }
}

impl PartialEq for Feature {
    fn eq(&self, other: &Self) -> bool {
        self.geometry == other.geometry && *self.read() == *other.read()
    }
}

/// A vector dataset: features of one shape type with the same properties.
#[derive(Debug)]
pub struct VectorDataset {
    pub shape_type: ShapeType,
    pub property_names: Vec<String>,
    pub features: Vec<Feature>,
    pub crs: Option<Crs>,
    index: OnceLock<SpatialIndex>,
}

impl Clone for VectorDataset {
    fn clone(&self) -> Self {
        VectorDataset::new(
            self.shape_type,
            self.property_names.clone(),
            self.features.clone(),
            self.crs.clone(),
        )
    }
}

impl VectorDataset {
    pub fn new(
        shape_type: ShapeType,
        property_names: Vec<String>,
        features: Vec<Feature>,
        crs: Option<Crs>,
    ) -> Self {
        Self {
            shape_type,
            property_names,
            features,
            crs,
            index: OnceLock::new(),
        }
    }

    /// The R-tree over the features' envelopes, built on first use.
    pub fn index(&self) -> &SpatialIndex {
        self.index.get_or_init(|| {
            SpatialIndex::new(self.features.iter().map(|f| Envelope::of(&f.geometry)))
        })
    }

    /// `gis:envelope-of` a dataset.
    pub fn envelope(&self) -> Envelope {
        self.features
            .iter()
            .map(|f| Envelope::of(&f.geometry))
            .fold(Envelope::empty(), Envelope::union)
    }

    /// The column of a property; names compare without regard to case.
    pub fn property_index(&self, name: &str) -> Option<usize> {
        self.property_names
            .iter()
            .position(|n| n.eq_ignore_ascii_case(name))
    }

    fn column(&self, name: &str) -> Result<usize> {
        self.property_index(name)
            .ok_or_else(|| Error::Invalid(format!("the dataset has no property {name}")))
    }

    /// `gis:property-value`.
    pub fn property_value(&self, feature: usize, name: &str) -> Option<Value> {
        let i = self.property_index(name)?;
        self.features.get(feature)?.property(i)
    }

    /// `gis:find-features`: text compares with case (NetLogo 7.0.4's gis extension does, though
    /// its documentation says otherwise), and `*` in the text matches any run of characters;
    /// numbers compare exactly.
    pub fn find_features(&self, name: &str, value: &Value) -> Result<Vec<usize>> {
        let i = self.column(name)?;
        Ok(self
            .features
            .iter()
            .enumerate()
            .filter(|(_, f)| f.property(i).is_some_and(|v| matches_value(&v, value)))
            .map(|(k, _)| k)
            .collect())
    }

    /// `gis:find-one-feature`: the first match, if any.
    pub fn find_one_feature(&self, name: &str, value: &Value) -> Result<Option<usize>> {
        Ok(self.find_features(name, value)?.into_iter().next())
    }

    /// `gis:find-less-than`: values strictly below.
    pub fn find_less_than(&self, name: &str, value: &Value) -> Result<Vec<usize>> {
        self.find_where(name, |v| {
            compare(v, value) == Some(std::cmp::Ordering::Less)
        })
    }

    /// `gis:find-greater-than`: values strictly above.
    pub fn find_greater_than(&self, name: &str, value: &Value) -> Result<Vec<usize>> {
        self.find_where(name, |v| {
            compare(v, value) == Some(std::cmp::Ordering::Greater)
        })
    }

    /// `gis:find-range`: values strictly between the two.
    pub fn find_range(&self, name: &str, min: &Value, max: &Value) -> Result<Vec<usize>> {
        self.find_where(name, |v| {
            compare(v, min) == Some(std::cmp::Ordering::Greater)
                && compare(v, max) == Some(std::cmp::Ordering::Less)
        })
    }

    fn find_where(&self, name: &str, keep: impl Fn(&Value) -> bool) -> Result<Vec<usize>> {
        let i = self.column(name)?;
        Ok(self
            .features
            .iter()
            .enumerate()
            .filter(|(_, f)| f.property(i).is_some_and(|v| keep(&v)))
            .map(|(k, _)| k)
            .collect())
    }

    /// `gis:property-minimum`: the least number in the property, `None` when it has none.
    pub fn property_minimum(&self, name: &str) -> Result<Option<f64>> {
        let i = self.column(name)?;
        Ok(self
            .features
            .iter()
            .filter_map(|f| f.property(i)?.as_number())
            .reduce(f64::min))
    }

    /// `gis:property-maximum`.
    pub fn property_maximum(&self, name: &str) -> Result<Option<f64>> {
        let i = self.column(name)?;
        Ok(self
            .features
            .iter()
            .filter_map(|f| f.property(i)?.as_number())
            .reduce(f64::max))
    }

    /// Features whose geometry intersects the given one, in dataset order; the R-tree picks the
    /// candidates.
    pub fn intersecting(&self, geometry: &Geometry<f64>) -> Vec<usize> {
        self.index()
            .candidates(Envelope::of(geometry))
            .into_iter()
            .filter(|&k| self.features[k].geometry.intersects(geometry))
            .collect()
    }

    /// Features within `distance` of a point (edges and insides included), in dataset order.
    pub fn within_distance(&self, x: f64, y: f64, distance: f64) -> Vec<usize> {
        let area = Envelope::new(x - distance, x + distance, y - distance, y + distance);
        self.index()
            .candidates(area)
            .into_iter()
            .filter(|&k| distance_to(&self.features[k].geometry, x, y) <= distance)
            .collect()
    }

    /// The `k` features nearest a point, nearest first, with their distances (0 inside a
    /// polygon). Ties keep dataset order.
    pub fn nearest(&self, x: f64, y: f64, k: usize) -> Vec<(usize, f64)> {
        let mut best: Vec<(usize, f64)> = Vec::new();
        for (i, lower_bound) in self.index().by_envelope_distance(x, y) {
            if best.len() == k && lower_bound > best[k - 1].1 {
                break;
            }
            let d = distance_to(&self.features[i].geometry, x, y);
            best.push((i, d));
            best.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
            best.truncate(k);
        }
        best
    }

    /// `gis:vertex-lists-of`: one list per point, line part or polygon ring (the outer ring,
    /// then its holes), as stored.
    pub fn vertex_lists(&self, feature: usize) -> Vec<Vec<(f64, f64)>> {
        vertex_lists(&self.features[feature].geometry)
    }

    /// `gis:centroid-of`: the mean of the points, the length-weighted mean of the segments'
    /// midpoints, or the area-weighted center of the polygons.
    pub fn centroid(&self, feature: usize) -> Option<(f64, f64)> {
        self.features[feature]
            .geometry
            .centroid()
            .map(|p| (p.x(), p.y()))
    }

    /// Transforms every coordinate into another coordinate system. A dataset without one is
    /// taken to be in it already, as the gis extension does.
    pub fn reproject(&mut self, to: &Crs) -> Result<()> {
        use geo::MapCoordsInPlace;
        if let Some(from) = self.crs.clone()
            && &from != to
        {
            let failure = std::cell::RefCell::new(None);
            for f in &mut self.features {
                f.geometry
                    .map_coords_in_place(|c| match from.transform(to, c.x, c.y) {
                        Ok((x, y)) => geo::coord! { x: x, y: y },
                        Err(e) => {
                            failure.borrow_mut().get_or_insert(e);
                            c
                        }
                    });
            }
            if let Some(e) = failure.into_inner() {
                return Err(e);
            }
            self.index = OnceLock::new();
        }
        self.crs = Some(to.clone());
        Ok(())
    }

    /// `gis:intersects?` with a whole dataset: whether any feature meets the geometry. Features
    /// are taken one by one, since overlapping polygons together aren't a valid geometry.
    pub fn intersects(&self, geometry: &Geometry<f64>) -> bool {
        !self.intersecting(geometry).is_empty()
    }
}

/// The distance from a point to a geometry, 0 when the point is on or inside it.
pub fn distance_to(geometry: &Geometry<f64>, x: f64, y: f64) -> f64 {
    use geo::{Distance, Euclidean};
    let p = geo::Point::new(x, y);
    Euclidean.distance(&p, geometry)
}

/// The vertex lists of a geometry, as `gis:vertex-lists-of` gives them.
pub fn vertex_lists(geometry: &Geometry<f64>) -> Vec<Vec<(f64, f64)>> {
    let ring = |l: &geo::LineString<f64>| l.coords().map(|c| (c.x, c.y)).collect::<Vec<_>>();
    let polygon = |p: &geo::Polygon<f64>, out: &mut Vec<Vec<(f64, f64)>>| {
        out.push(ring(p.exterior()));
        out.extend(p.interiors().iter().map(ring));
    };
    let mut out = Vec::new();
    match geometry {
        Geometry::Point(p) => out.push(vec![(p.x(), p.y())]),
        Geometry::MultiPoint(m) => out.extend(m.iter().map(|p| vec![(p.x(), p.y())])),
        Geometry::LineString(l) => out.push(ring(l)),
        Geometry::MultiLineString(m) => out.extend(m.iter().map(ring)),
        Geometry::Polygon(p) => polygon(p, &mut out),
        Geometry::MultiPolygon(m) => m.iter().for_each(|p| polygon(p, &mut out)),
        Geometry::GeometryCollection(c) => c.iter().for_each(|g| out.extend(vertex_lists(g))),
        Geometry::Line(l) => out.push(vec![(l.start.x, l.start.y), (l.end.x, l.end.y)]),
        Geometry::Rect(r) => out.push(ring(r.to_polygon().exterior())),
        Geometry::Triangle(t) => out.push(ring(t.to_polygon().exterior())),
    }
    out
}

/// `gis:relationship-of`: the DE-9IM matrix as nine characters (`F`, `0`, `1`, `2`), rows for
/// the interior, boundary and exterior of `a` and columns for those of `b`.
pub fn relationship(a: &Geometry<f64>, b: &Geometry<f64>) -> String {
    use geo::coordinate_position::CoordPos;
    use geo::dimensions::Dimensions;
    let m = a.relate(b);
    let parts = [CoordPos::Inside, CoordPos::OnBoundary, CoordPos::Outside];
    let mut out = String::with_capacity(9);
    for r in parts {
        for c in parts {
            out.push(match m.get(r, c) {
                Dimensions::Empty => 'F',
                Dimensions::ZeroDimensional => '0',
                Dimensions::OneDimensional => '1',
                Dimensions::TwoDimensional => '2',
            });
        }
    }
    out
}

/// `gis:have-relationship?`: whether the DE-9IM matrix matches a pattern of `T`, `F`, `*`, `0`,
/// `1` and `2`.
pub fn have_relationship(a: &Geometry<f64>, b: &Geometry<f64>, pattern: &str) -> Result<bool> {
    let pattern: Vec<char> = pattern.chars().collect();
    if pattern.len() != 9 {
        return Err(Error::Invalid(format!(
            "a relationship pattern has nine characters, not {}",
            pattern.len()
        )));
    }
    let actual: Vec<char> = relationship(a, b).chars().collect();
    let mut all = true;
    for (p, m) in pattern.iter().zip(&actual) {
        all &= match p.to_ascii_uppercase() {
            '*' => true,
            'T' => *m != 'F',
            'F' | '0' | '1' | '2' => p.to_ascii_uppercase() == *m,
            other => {
                return Err(Error::Invalid(format!(
                    "{other} can't be in a relationship pattern"
                )));
            }
        };
    }
    Ok(all)
}

/// `gis:intersects?`.
pub fn intersects(a: &Geometry<f64>, b: &Geometry<f64>) -> bool {
    a.relate(b).is_intersects()
}

/// `gis:contains?`: every point of `b` is in `a` and their interiors meet.
pub fn contains(a: &Geometry<f64>, b: &Geometry<f64>) -> bool {
    a.relate(b).is_contains()
}

/// `gis:contained-by?`.
pub fn contained_by(a: &Geometry<f64>, b: &Geometry<f64>) -> bool {
    a.relate(b).is_within()
}

fn matches_value(have: &Value, want: &Value) -> bool {
    match (have, want) {
        (Value::Number(a), Value::Number(b)) => a == b,
        (Value::Text(a), Value::Text(pattern)) => wildcard_match(pattern, a),
        (Value::Number(a), Value::Text(pattern)) => wildcard_match(pattern, &format_number(*a)),
        (Value::Bool(a), Value::Bool(b)) => a == b,
        _ => false,
    }
}

fn compare(have: &Value, other: &Value) -> Option<std::cmp::Ordering> {
    match (have, other) {
        (Value::Number(a), Value::Number(b)) => a.partial_cmp(b),
        // Text compares character by character, upper case before lower.
        (Value::Text(a), Value::Text(b)) => Some(a.cmp(b)),
        _ => None,
    }
}

/// A number as NetLogo prints it: whole numbers without a decimal point.
fn format_number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

/// Whether `text` matches `pattern`, case included, where `*` matches any run of characters.
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut i, mut j) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while j < t.len() {
        if i < p.len() && p[i] == '*' {
            star = Some((i, j));
            i += 1;
        } else if i < p.len() && p[i] == t[j] {
            i += 1;
            j += 1;
        } else if let Some((si, sj)) = star {
            i = si + 1;
            j = sj + 1;
            star = Some((si, sj + 1));
        } else {
            return false;
        }
    }
    p[i..].iter().all(|&c| c == '*')
}

#[cfg(test)]
mod tests {
    use super::*;
    use geo::{coord, polygon};

    fn square(x0: f64, y0: f64, side: f64) -> Geometry<f64> {
        Geometry::Polygon(polygon![
            (x: x0, y: y0), (x: x0 + side, y: y0), (x: x0 + side, y: y0 + side),
            (x: x0, y: y0 + side), (x: x0, y: y0)
        ])
    }

    fn dataset() -> VectorDataset {
        let rows: [(f64, &str, f64); 5] = [
            (1.0, "Farm", 0.0),
            (2.0, "forest", 10.0),
            (3.0, "FOREST edge", 20.0),
            (4.0, "lake", 30.0),
            (5.0, "farm", 40.0),
        ];
        let features = rows
            .iter()
            .map(|(id, zone, x)| {
                Feature::new(
                    square(*x, 0.0, 8.0),
                    vec![Value::Number(*id), Value::Text(zone.to_string())],
                )
            })
            .collect();
        VectorDataset::new(
            ShapeType::Polygon,
            vec!["ID".into(), "ZONE".into()],
            features,
            None,
        )
    }

    #[test]
    fn wildcards_keep_case() {
        assert!(wildcard_match("P0*", "P012"));
        assert!(!wildcard_match("p0*", "P012"));
        assert!(wildcard_match("*", ""));
        assert!(wildcard_match("a*b*c", "aXXbYYc"));
        assert!(!wildcard_match("a*b*c", "aXXbYY"));
        assert!(!wildcard_match("forest", "FoReSt"));
        assert!(!wildcard_match("forest", "forest edge"));
        assert!(wildcard_match("*st*", "forest edge"));
    }

    #[test]
    fn feature_queries() {
        let d = dataset();
        let text = |s: &str| Value::Text(s.into());
        assert_eq!(d.find_features("zone", &text("forest")).unwrap(), vec![1]);
        assert_eq!(d.find_features("ZONE", &text("*OREST*")).unwrap(), vec![2]);
        assert_eq!(d.find_features("ID", &Value::Number(4.0)).unwrap(), vec![3]);
        assert_eq!(d.find_one_feature("ZONE", &text("farm")).unwrap(), Some(4));
        assert_eq!(d.find_one_feature("ZONE", &text("sea")).unwrap(), None);
        assert_eq!(
            d.find_less_than("ID", &Value::Number(3.0)).unwrap(),
            vec![0, 1]
        );
        assert_eq!(
            d.find_greater_than("ID", &Value::Number(3.0)).unwrap(),
            vec![3, 4]
        );
        assert_eq!(
            d.find_range("ID", &Value::Number(1.0), &Value::Number(4.0))
                .unwrap(),
            vec![1, 2]
        );
        assert_eq!(d.property_minimum("ID").unwrap(), Some(1.0));
        assert_eq!(d.property_maximum("ID").unwrap(), Some(5.0));
        assert!(d.find_features("nothing", &Value::Number(1.0)).is_err());
        assert_eq!(d.property_value(2, "zone"), Some(text("FOREST edge")));
        assert_eq!(d.envelope().to_list(), [0.0, 48.0, 0.0, 8.0]);
    }

    #[test]
    fn spatial_queries_use_the_index_and_agree_with_brute_force() {
        let d = dataset();
        let probe = square(7.0, 7.0, 4.0);
        assert_eq!(d.intersecting(&probe), vec![0, 1]);
        assert_eq!(d.within_distance(9.0, 4.0, 1.0), vec![0, 1]);
        assert_eq!(d.within_distance(9.0, 4.0, 0.5), Vec::<usize>::new());
        let near = d.nearest(25.0, 4.0, 2);
        assert_eq!(near, vec![(2, 0.0), (3, 5.0)]);
        // Brute force over a grid of probes.
        for i in 0..50 {
            let x = i as f64 - 1.5;
            let brute: Vec<usize> = (0..5)
                .filter(|&k| distance_to(&d.features[k].geometry, x, 9.0) <= 2.0)
                .collect();
            assert_eq!(d.within_distance(x, 9.0, 2.0), brute, "x = {x}");
        }
    }

    #[test]
    fn relationships_follow_de9im() {
        let a = square(0.0, 0.0, 2.0);
        let b = square(1.0, 1.0, 2.0);
        let inner = square(0.5, 0.5, 1.0);
        let far = square(5.0, 5.0, 1.0);
        let touching = square(2.0, 0.0, 2.0);
        assert_eq!(relationship(&a, &b), "212101212");
        assert_eq!(relationship(&a, &far), "FF2FF1212");
        assert_eq!(relationship(&a, &inner), "212FF1FF2");
        assert_eq!(relationship(&a, &touching), "FF2F11212");
        assert!(contains(&a, &inner) && contained_by(&inner, &a));
        assert!(!contains(&a, &b) && intersects(&a, &b) && !intersects(&a, &far));
        assert!(intersects(&a, &touching));
        assert!(have_relationship(&a, &b, "T*T***T**").unwrap());
        assert!(!have_relationship(&a, &far, "T********").unwrap());
        assert!(have_relationship(&a, &b, "T*").is_err());
    }

    #[test]
    fn vertex_lists_and_centroids() {
        let with_hole = Geometry::Polygon(geo::Polygon::new(
            geo::LineString::from(vec![
                (0.0, 0.0),
                (4.0, 0.0),
                (4.0, 4.0),
                (0.0, 4.0),
                (0.0, 0.0),
            ]),
            vec![geo::LineString::from(vec![
                (1.0, 1.0),
                (1.0, 2.0),
                (2.0, 2.0),
                (2.0, 1.0),
                (1.0, 1.0),
            ])],
        ));
        let lists = vertex_lists(&with_hole);
        assert_eq!(lists.len(), 2);
        assert_eq!(lists[1][0], (1.0, 1.0));
        let d = VectorDataset::new(
            ShapeType::Polygon,
            vec![],
            vec![Feature::new(with_hole, vec![])],
            None,
        );
        // (16 * (2, 2) - 1 * (1.5, 1.5)) / 15
        let (cx, cy) = d.centroid(0).unwrap();
        assert!((cx - 30.5 / 15.0).abs() < 1e-12 && (cy - 30.5 / 15.0).abs() < 1e-12);
        let line: Geometry<f64> = Geometry::LineString(geo::LineString::new(vec![
            coord! { x: 0.0, y: 0.0 },
            coord! { x: 2.0, y: 0.0 },
            coord! { x: 2.0, y: 1.0 },
        ]));
        let c = line.centroid().unwrap();
        // Midpoints (1, 0) weight 2 and (2, 0.5) weight 1.
        assert!((c.x() - 4.0 / 3.0).abs() < 1e-12 && (c.y() - 0.5 / 3.0).abs() < 1e-12);
    }
}
