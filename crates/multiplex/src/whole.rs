//! Measures of the whole network: the
//! interconnectedness of Baggio et al. (2016), equation 2, and the components of all the layers
//! taken together.

use crate::network::{Error, Multiplex, interlayer_sum};

impl Multiplex {
    /// The sum over the nodes of k (k − 1), with k the number of layers the node has a copy in:
    /// the number of interlayer links, counting each pair of layers both ways. A node has a
    /// copy in a layer where it is active, in the context's activity direction; under the
    /// cascade [`crate::Cascade::None`] the copies are those of the reference, less the removed
    /// nodes and layers.
    pub fn interlayer_links(&self) -> u64 {
        interlayer_sum(&self.copies(self.activity), self.who.len())
    }

    /// `multiplex:interconnectedness`: Σ k (k − 1) / (N₀ · L₀ · (L₀ − 1)), from 0 (no node is
    /// in two layers) to 1 (every node is in every layer). N₀ and L₀ are the context's node and
    /// layer counts, removed ones included, so a removal can only lower it. 0 when the context
    /// has no nodes or fewer than two layers.
    pub fn interconnectedness(&self) -> f64 {
        let (n, l) = (self.who.len() as u64, self.layers.len() as u64);
        if n == 0 || l < 2 {
            return 0.0;
        }
        self.interlayer_links() as f64 / (n * l * (l - 1)) as f64
    }

    /// `multiplex:relative-interconnectedness`: the interconnectedness over its value at the
    /// reference (when the context was set, or the last snapshot): the two sums of k (k − 1)
    /// divided, so exactly 1 on the reference itself. Removals can only lower it. It passes 1
    /// when the model has added links since the reference, so that a node is in more layers
    /// than it was. An error when the reference has no interlayer links.
    pub fn relative_interconnectedness(&self) -> Result<f64, Error> {
        let reference = self.reference.sums[self.activity.place()];
        if reference == 0 {
            return Err(Error::Undefined(
                "the network had no node in two layers when the context was set or the last \
                 snapshot was taken, so there is nothing to compare with; take a snapshot once \
                 the links are made"
                    .to_string(),
            ));
        }
        Ok(self.interlayer_links() as f64 / reference as f64)
    }

    /// `multiplex:components`: the weak components of all the layers taken together, each as
    /// its nodes in who order: the largest first, and of two the same size, the one with the
    /// smallest who. A node without links is a component of its own; a removed node is in
    /// none.
    pub fn components(&self) -> Vec<Vec<usize>> {
        let n = self.who.len();
        let mut parent: Vec<usize> = (0..n).collect();
        fn root(parent: &mut [usize], mut x: usize) -> usize {
            while parent[x] != x {
                parent[x] = parent[parent[x]];
                x = parent[x];
            }
            x
        }
        for layer in &self.layers {
            for edge in &layer.edges {
                let (a, b) = (root(&mut parent, edge.from), root(&mut parent, edge.to));
                // The smaller node leads, so a component's root is its smallest node.
                if a != b {
                    parent[a.max(b)] = a.min(b);
                }
            }
        }
        let mut members: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (node, &removed) in self.removed.iter().enumerate() {
            if !removed {
                let r = root(&mut parent, node);
                members[r].push(node);
            }
        }
        let mut components: Vec<Vec<usize>> =
            members.into_iter().filter(|c| !c.is_empty()).collect();
        components.sort_by(|a, b| b.len().cmp(&a.len()).then(a[0].cmp(&b[0])));
        components
    }

    /// `multiplex:largest-component-share`: the largest component's size over N₀; 0 when no
    /// node is left.
    pub fn largest_component_share(&self) -> f64 {
        match self.components().first() {
            Some(largest) => largest.len() as f64 / self.who.len() as f64,
            None => 0.0,
        }
    }
}
