//! The world's shape: its patch grid's bounds, whether its edges wrap, its patch size in the
//! view, and each patch's neighbors.

use super::*;

impl World {
    /// The view's pixels per patch (13 until the host says otherwise, NetLogo's default).
    pub fn patch_size(&self) -> f64 {
        self.patch_size
    }

    /// Sets the view's pixels per patch, which must be more than 0.
    pub fn set_patch_size(&mut self, size: f64) {
        self.patch_size = size;
    }

    /// `resize-world`: a patch grid of new bounds, edges wrapping as before. With the world's
    /// own bounds nothing changes; otherwise every turtle and link dies (who numbers start
    /// again from 0), the patches are new, the drawing is cleared and so is the tick counter
    /// (the NetLogo Dictionary; NetLogo 7.0.4, `tests/primitives.rs` in the native bridge).
    /// Globals keep their values.
    pub fn resize(&mut self, min_pxcor: i32, max_pxcor: i32, min_pycor: i32, max_pycor: i32) {
        let t = Topology {
            min_pxcor,
            max_pxcor,
            min_pycor,
            max_pycor,
            ..self.topology
        };
        if t == self.topology {
            return;
        }
        self.clear_turtles();
        self.topology = t;
        self.neighbor_table = OnceLock::new();
        self.patch_turtles = vec![Here::new(); t.patch_count()].into();
        self.clear_patches();
        self.clear_ticks();
        self.draw(DrawEvent::Clear);
    }

    /// `set-topology`: whether the edges wrap, with the world's bounds and agents as they are.
    pub fn set_wrapping(&mut self, wrap_x: bool, wrap_y: bool) {
        if self.topology.wrap_x == wrap_x && self.topology.wrap_y == wrap_y {
            return;
        }
        self.topology.wrap_x = wrap_x;
        self.topology.wrap_y = wrap_y;
        self.neighbor_table = OnceLock::new();
    }

    pub fn topology(&self) -> &Topology {
        &self.topology
    }

    /// A patch's neighbors in NetLogo's order, written into `out`: how many there are
    /// ([`Topology::neighbors_into`]).
    #[inline]
    pub fn neighbors_into(&self, p: PatchId, eight: bool, out: &mut [PatchId; 8]) -> usize {
        let table = self
            .neighbor_table
            .get_or_init(|| self.topology.neighbor_table().map(Arc::new));
        match table {
            Some(t) => t.neighbors_into(p, eight, out),
            None => self.topology.neighbors_into(p, eight, out),
        }
    }
}
