# Network measures

`logos_nw::Graph` computes common measures directly from an edge list. Nodes are identified by
their zero-based position. The degree distribution is a histogram indexed by degree; for this
measure, links are treated as undirected and parallel links count once. Clustering coefficients
are per-node, mean shortest path uses unweighted BFS, and `weak_components` returns each
connected component.

For example, a four-node ring has degree distribution `[0, 0, 4]`, clustering coefficient `0`
for every node, mean shortest path `4 / 3`, and one connected component.

The degree distribution holds counts, not fractions, and a link from a node to itself is ignored.
A clustering coefficient is 0 for a node with fewer than two neighbors, as in NetLogo's
`nw:clustering-coefficient` (local clustering per Watts and Strogatz 1998). `mean_path_length`
takes optional link weights (`None` means unweighted breadth-first search), averages over node
pairs (Newman 2010, *Networks*, section 6.10) and returns `None` for a graph with fewer than two
nodes or with a pair that cannot reach each other, as NetLogo's `nw:mean-path-length` returns
`false`. `weak_components` ignores link direction.
