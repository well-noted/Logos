//! GIS envelopes and the transformation between GIS and NetLogo coordinates.

use crate::{Error, Result};

/// A bounding rectangle, in the gis extension's list order `[min-x max-x min-y max-y]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Envelope {
    pub min_x: f64,
    pub max_x: f64,
    pub min_y: f64,
    pub max_y: f64,
}

impl Envelope {
    pub fn new(min_x: f64, max_x: f64, min_y: f64, max_y: f64) -> Self {
        Self {
            min_x,
            max_x,
            min_y,
            max_y,
        }
    }

    /// From the four-number list the gis primitives take; the order of each pair may be
    /// reversed.
    pub fn from_list(list: [f64; 4]) -> Self {
        let [a, b, c, d] = list;
        Self::new(a.min(b), a.max(b), c.min(d), c.max(d))
    }

    /// The four-number list the gis primitives report.
    pub fn to_list(self) -> [f64; 4] {
        [self.min_x, self.max_x, self.min_y, self.max_y]
    }

    /// The envelope of no points: `union` and `expand` grow it from nothing.
    pub fn empty() -> Self {
        Self::new(
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        )
    }

    pub fn is_empty(self) -> bool {
        !(self.min_x <= self.max_x && self.min_y <= self.max_y)
    }

    pub fn width(self) -> f64 {
        self.max_x - self.min_x
    }

    pub fn height(self) -> f64 {
        self.max_y - self.min_y
    }

    pub fn center(self) -> (f64, f64) {
        (
            (self.min_x + self.max_x) / 2.0,
            (self.min_y + self.max_y) / 2.0,
        )
    }

    pub fn expand(&mut self, x: f64, y: f64) {
        self.min_x = self.min_x.min(x);
        self.max_x = self.max_x.max(x);
        self.min_y = self.min_y.min(y);
        self.max_y = self.max_y.max(y);
    }

    /// `gis:envelope-union-of`.
    pub fn union(self, other: Envelope) -> Envelope {
        Envelope::new(
            self.min_x.min(other.min_x),
            self.max_x.max(other.max_x),
            self.min_y.min(other.min_y),
            self.max_y.max(other.max_y),
        )
    }

    /// Whether the point is inside or on the edge.
    pub fn contains(self, x: f64, y: f64) -> bool {
        x >= self.min_x && x <= self.max_x && y >= self.min_y && y <= self.max_y
    }

    /// Whether the two share at least one point (edges included).
    pub fn intersects(self, other: Envelope) -> bool {
        !(other.min_x > self.max_x
            || other.max_x < self.min_x
            || other.min_y > self.max_y
            || other.max_y < self.min_y)
    }

    /// The envelope of a geometry; empty for an empty geometry.
    pub fn of<G: geo::BoundingRect<f64>>(geometry: &G) -> Envelope {
        let rect: Option<geo::Rect<f64>> = geometry.bounding_rect().into();
        match rect {
            Some(r) => Envelope::new(r.min().x, r.max().x, r.min().y, r.max().y),
            None => Envelope::empty(),
        }
    }

    pub fn to_polygon(self) -> geo::Polygon<f64> {
        geo::Rect::new(
            geo::coord! { x: self.min_x, y: self.min_y },
            geo::coord! { x: self.max_x, y: self.max_y },
        )
        .to_polygon()
    }
}

/// The linear map from GIS coordinates to NetLogo coordinates:
/// `netlogo = (gis - gis_center) * scale + netlogo_center`, for x and y separately.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transformation {
    pub scale_x: f64,
    pub scale_y: f64,
    gis_center: (f64, f64),
    netlogo_center: (f64, f64),
}

impl Transformation {
    /// `gis:set-transformation`: one scale for x and y, the smaller of the two that map each
    /// range onto the other, with the GIS envelope centered in the NetLogo one.
    pub fn new(gis: Envelope, netlogo: Envelope) -> Result<Self> {
        let sx = netlogo.width() / gis.width();
        let sy = netlogo.height() / gis.height();
        let scale = match (sx.is_finite(), sy.is_finite()) {
            (true, true) => sx.min(sy),
            (true, false) => sx,
            (false, true) => sy,
            (false, false) => return Err(degenerate(gis)),
        };
        Self::with_scales(gis, netlogo, scale, scale)
    }

    /// `gis:set-transformation-ds`: x and y scaled separately, so the GIS envelope fills the
    /// NetLogo one.
    pub fn differential(gis: Envelope, netlogo: Envelope) -> Result<Self> {
        let sx = netlogo.width() / gis.width();
        let sy = netlogo.height() / gis.height();
        if !sx.is_finite() || !sy.is_finite() {
            return Err(degenerate(gis));
        }
        Self::with_scales(gis, netlogo, sx, sy)
    }

    fn with_scales(gis: Envelope, netlogo: Envelope, sx: f64, sy: f64) -> Result<Self> {
        if !(sx > 0.0 && sy > 0.0) {
            return Err(degenerate(gis));
        }
        Ok(Self {
            scale_x: sx,
            scale_y: sy,
            gis_center: gis.center(),
            netlogo_center: netlogo.center(),
        })
    }

    pub fn to_netlogo(&self, x: f64, y: f64) -> (f64, f64) {
        (
            (x - self.gis_center.0) * self.scale_x + self.netlogo_center.0,
            (y - self.gis_center.1) * self.scale_y + self.netlogo_center.1,
        )
    }

    pub fn to_gis(&self, x: f64, y: f64) -> (f64, f64) {
        (
            (x - self.netlogo_center.0) / self.scale_x + self.gis_center.0,
            (y - self.netlogo_center.1) / self.scale_y + self.gis_center.1,
        )
    }

    /// A NetLogo envelope in GIS coordinates.
    pub fn envelope_to_gis(&self, netlogo: Envelope) -> Envelope {
        let (x0, y0) = self.to_gis(netlogo.min_x, netlogo.min_y);
        let (x1, y1) = self.to_gis(netlogo.max_x, netlogo.max_y);
        Envelope::new(x0, x1, y0, y1)
    }

    /// A GIS envelope in NetLogo coordinates.
    pub fn envelope_to_netlogo(&self, gis: Envelope) -> Envelope {
        let (x0, y0) = self.to_netlogo(gis.min_x, gis.min_y);
        let (x1, y1) = self.to_netlogo(gis.max_x, gis.max_y);
        Envelope::new(x0, x1, y0, y1)
    }
}

fn degenerate(gis: Envelope) -> Error {
    Error::Invalid(format!(
        "the GIS envelope {:?} has no width and no height",
        gis.to_list()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniform_scale_centers_the_narrower_side() {
        // 10 km by 7.5 km onto a 41 by 31 patch world: x limits the scale (0.0041 per meter),
        // and y is centered with room to spare.
        let gis = Envelope::new(500_000.0, 510_000.0, 5_000_000.0, 5_007_500.0);
        let world = Envelope::new(-20.5, 20.5, -15.5, 15.5);
        let t = Transformation::new(gis, world).unwrap();
        let near =
            |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9;
        assert_eq!(t.scale_x, 41.0 / 10_000.0);
        assert_eq!(t.scale_y, t.scale_x);
        assert!(near(t.to_netlogo(500_000.0, 5_003_750.0), (-20.5, 0.0)));
        assert!(near(t.to_netlogo(510_000.0, 5_003_750.0), (20.5, 0.0)));
        assert!(near(t.to_netlogo(505_000.0, 5_007_500.0), (0.0, 15.375)));
        let back = t.envelope_to_gis(world);
        assert!((back.min_y - (5_003_750.0 - 15.5 / 0.0041)).abs() < 1e-6);
        let (gx, gy) = t.to_gis(3.0, -2.0);
        let (x, y) = t.to_netlogo(gx, gy);
        assert!((x - 3.0).abs() < 1e-9 && (y + 2.0).abs() < 1e-9);
    }

    #[test]
    fn differential_scale_fills_both_ranges() {
        let gis = Envelope::new(0.0, 100.0, 0.0, 10.0);
        let world = Envelope::new(-5.0, 5.0, -5.0, 5.0);
        let t = Transformation::differential(gis, world).unwrap();
        assert_eq!(t.to_netlogo(0.0, 0.0), (-5.0, -5.0));
        assert_eq!(t.to_netlogo(100.0, 10.0), (5.0, 5.0));
        assert!(Transformation::differential(Envelope::new(1.0, 1.0, 0.0, 1.0), world).is_err());
        // A point envelope can't be mapped; a line can, with one scale.
        assert!(Transformation::new(Envelope::new(1.0, 1.0, 2.0, 2.0), world).is_err());
        assert!(Transformation::new(Envelope::new(0.0, 10.0, 2.0, 2.0), world).is_ok());
    }

    #[test]
    fn envelope_lists_and_unions() {
        let e = Envelope::from_list([3.0, 1.0, 4.0, 2.0]);
        assert_eq!(e.to_list(), [1.0, 3.0, 2.0, 4.0]);
        let mut empty = Envelope::empty();
        assert!(empty.is_empty());
        empty.expand(5.0, 6.0);
        assert_eq!(empty.union(e).to_list(), [1.0, 5.0, 2.0, 6.0]);
        assert!(e.intersects(Envelope::new(3.0, 9.0, 4.0, 9.0)));
        assert!(!e.intersects(Envelope::new(3.1, 9.0, 4.0, 9.0)));
    }
}
