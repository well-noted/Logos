# Diversity indices

The multiplex node measures can summarize how a node's links are distributed across layers.
For non-negative abundances `x` in each layer, let `p = x / sum(x)`.

- **Shannon diversity:** `H = -sum(p ln p)`, using natural logarithms.
- **Simpson diversity:** `1 - sum(p^2)`, the Gini-Simpson index (the with-replacement form).
  It is not Simpson's unbiased `1 - sum(n(n-1)) / (N(N-1))`, and it is not the dominance
  `sum(p^2)` or the inverse Simpson `1 / sum(p^2)`.
- **Pielou evenness:** `H / ln(S)` (Pielou 1966), where `S` is the number of non-empty layers.

Sources: Shannon 1948; Magurran 2004, *Measuring Biological Diversity*, chapter 4. For
example, abundances `[50 30 20]` give Shannon diversity `1.0296530141`, Simpson
diversity `0.62`, and evenness `0.9372305632`. Empty or all-zero samples have diversity zero;
evenness is zero when fewer than two layers are occupied. Negative or non-finite abundances
return `NaN`.

The Rust helpers are `multiplex::shannon_diversity`, `simpson_diversity`, and `evenness`.
`Multiplex::shannon_diversity`, `Multiplex::simpson_diversity`, and `Multiplex::evenness`
apply the same formulas to a node's per-layer link counts in the requested direction.
