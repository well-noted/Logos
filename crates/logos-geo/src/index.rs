//! An R-tree over envelopes (`rstar`). It finds candidates; callers test the exact geometry.

use rstar::primitives::{GeomWithData, Rectangle};
use rstar::{AABB, RTree};

use crate::Envelope;

type Entry = GeomWithData<Rectangle<[f64; 2]>, usize>;

/// An R-tree over items' envelopes, each item known by its position.
#[derive(Debug)]
pub struct SpatialIndex {
    tree: RTree<Entry>,
}

impl SpatialIndex {
    /// Indexes items by envelope; empty envelopes (empty geometries) are left out.
    pub fn new(envelopes: impl Iterator<Item = Envelope>) -> Self {
        let entries = envelopes
            .enumerate()
            .filter(|(_, e)| !e.is_empty())
            .map(|(i, e)| {
                GeomWithData::new(
                    Rectangle::from_corners([e.min_x, e.min_y], [e.max_x, e.max_y]),
                    i,
                )
            })
            .collect();
        Self {
            tree: RTree::bulk_load(entries),
        }
    }

    pub fn len(&self) -> usize {
        self.tree.size()
    }

    pub fn is_empty(&self) -> bool {
        self.tree.size() == 0
    }

    /// Items whose envelope meets the given one (edges included), in item order.
    pub fn candidates(&self, area: Envelope) -> Vec<usize> {
        if area.is_empty() {
            return Vec::new();
        }
        let aabb = AABB::from_corners([area.min_x, area.min_y], [area.max_x, area.max_y]);
        let mut out: Vec<usize> = self
            .tree
            .locate_in_envelope_intersecting(&aabb)
            .map(|e| e.data)
            .collect();
        out.sort_unstable();
        out
    }

    /// Items in order of the distance from the point to their envelope, with that distance,
    /// which is never more than the distance to the item itself.
    pub fn by_envelope_distance(&self, x: f64, y: f64) -> impl Iterator<Item = (usize, f64)> + '_ {
        self.tree
            .nearest_neighbor_iter_with_distance_2(&[x, y])
            .map(|(e, d2)| (e.data, d2.sqrt()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small linear congruential generator, so the test needs no random-number crate.
    fn lcg(state: &mut u64) -> f64 {
        *state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (*state >> 11) as f64 / (1u64 << 53) as f64
    }

    #[test]
    fn candidates_agree_with_a_linear_scan() {
        let mut s = 7;
        let boxes: Vec<Envelope> = (0..500)
            .map(|_| {
                let (x, y) = (lcg(&mut s) * 1000.0, lcg(&mut s) * 1000.0);
                let (w, h) = (lcg(&mut s) * 30.0, lcg(&mut s) * 30.0);
                Envelope::new(x, x + w, y, y + h)
            })
            .collect();
        let index = SpatialIndex::new(boxes.iter().copied());
        assert_eq!(index.len(), 500);
        for _ in 0..200 {
            let (x, y) = (lcg(&mut s) * 1000.0, lcg(&mut s) * 1000.0);
            let probe = Envelope::new(x, x + 60.0, y, y + 40.0);
            let scan: Vec<usize> = (0..boxes.len())
                .filter(|&i| boxes[i].intersects(probe))
                .collect();
            assert_eq!(index.candidates(probe), scan);
        }
        let order: Vec<f64> = index
            .by_envelope_distance(500.0, 500.0)
            .map(|p| p.1)
            .collect();
        assert_eq!(order.len(), 500);
        assert!(order.windows(2).all(|w| w[0] <= w[1]));
        assert!(index.candidates(Envelope::empty()).is_empty());
    }
}
