# Economics paradigms library

The economics library writes five independent groups of plain NetLogo 7.0.4 reporters into a
model's folder: strategic reporting with detection risk, directed cross-breed ties, a true and a
reported payoff, credit-chain bankruptcy, and collateral-constrained borrowing. It is a library of
the same family as the noise-color library (`docs/noise-color-library.md`) and the fire-spread
library (`docs/fire-spread-library.md`): one generated file beside the model
(`economics-paradigms.nls`), one include, and names that say what they are (all start `ecp-`). It
has **no settings file** and does not touch the behavior library (`behavior.rs`): the existing
behavior paradigms stay as they are, and a model can pass these reporters' results to them.

The file is not `economics.nls`: the Circular Financing model has its own file of that name, with
names that start `econ-`. Nothing here clashes with those names.

The file declares no globals, breeds, or variables. Every reporter takes what it needs as arguments
and reports a number, a boolean, or a list. The five groups are separate paradigms in the catalog
(`economics.list`): a model can use one without the others. They share one helper, `ecp-sum`, which
adds a list in order.

Each form below is marked **published** (printed in a cited paper) or **constructed** (built for
this library and not attributed to the papers). **[V]** marks a value or form that was read only
through a secondary source, so it must be checked at the source before a model relies on it.

## Where it lives

- `crates/logos-capabilities/src/economics.rs`: the catalog, the include and file writer, and the
  capabilities `economics.list`, `economics.read`, and `economics.apply`.
- `crates/logos-capabilities/src/economics_paradigms.nls`: the NetLogo code, which is the file
  written to a model.
- In a model's folder: `economics-paradigms.nls`, and `__includes [ "economics-paradigms.nls" ]` in
  the model's code. Nothing else is added. The file's locals that clash with the model's own names
  are renamed when it is written, as the other libraries' are.
- Export feature `economics-library` carries the file with the model.
- `crates/logos-capabilities/tests/economics.rs`, with the fixtures in
  `tests/economics_fixtures/` (see Checks).

## Method rule

Only `+ - * /`, `min`, `max`, `abs`, and comparisons are used: no `^`, `exp`, `ln`, or trigonometry,
and no `sum` or `mean` (sums are taken in list order, as `ecp-sum` states). Every one of these is
exactly rounded or exact, so the same inputs give the same double in NetLogo, the native engine and
a plain Python version. Reporters that draw random numbers say so in the catalog
(`drawsRandomNumbers`) and draw from the caller's generator; there are three: `ecp-draw-detection`,
`ecp-bat-prices`, and `ecp-assign-partners`.

## 1. Strategic or deceptive reporting

An agent that can overstate what it reports weighs the gain against the chance of detection times
the loss, and holds beliefs about whether its partners report honestly.

Source for the trade-off: Becker, G. S. (1968). Crime and punishment: An economic approach.
*Journal of Political Economy*, 76(2), 169-217: an agent offends when the gain exceeds the expected
punishment, the detection-and-conviction probability times the penalty. **[V]** The exact form is to
be checked at the source.

| Reporter | What | Source |
| --- | --- | --- |
| `ecp-expected-penalty p penalty` | `p * penalty` | published (Becker) |
| `ecp-misreport-value gain p penalty` | `gain - p * penalty` | published (Becker) |
| `ecp-detect-probability base slope stock scale` | `min(1, max(0, base + slope * stock / max(1e-9, scale)))` | constructed |
| `ecp-overstatement-value share revenue tax stock base slope scale penalty-rate reputation-cost` | `(1 - tax) * share * revenue - p * (penalty-rate * stock-after + reputation-cost)` with `p` from the detection function on the stock after | constructed, on Becker's form |
| `ecp-detected? p u` | `u < p` for the caller's uniform draw | constructed |
| `ecp-draw-detection p` | `random-float 1 < p` (draws) | constructed |
| `ecp-reputation-update rep detected? loss recovery` | `rep * (1 - loss)` after a detection, else `rep` moves toward 1 by `recovery` | constructed |
| `ecp-belief-new / -update / -fade / -honest` | A Beta-count belief about a partner's honesty: counts `[honest dishonest]`, add an observation, forget by a factor, `honest / (honest + dishonest)` | constructed |
| `ecp-best-index values` | position of the largest value (first if tied) | constructed |

The detection function, the reputation update and the belief counts are constructed: they are not
in Becker or any other cited paper. Karpoff, Lee and Martin (2008), "The Cost to Firms of Cooking
the Books", *Journal of Financial and Quantitative Analysis*, 43(3), is a calibration anchor for the
size of penalty against reputation loss (about 0.36 expected legal penalty
and 2.71 lost reputation per dollar of inflated market value; **[V]**). The code does not use their numbers.

## 2. Directed cross-breed ties

Reporters for an agent on one end of directed ties (supplier to customer, lender to borrower) to
read the state of the agents on the other end and decide from it. **Constructed**: there is no
published paradigm behind it, so it cites none. The model declares its own directed link breed
(`directed-link-breed [ supplies supply ]`); the library takes the partners as an agentset and a
getter as an anonymous reporter, so it declares no breed.

| Reporter | What |
| --- | --- |
| `ecp-partner-values partners getter` | the getter's value for each partner, in who order; `getter` is `[ p -> [capital] of p ]` |
| `ecp-weighted-mean values weights` | sum of `v * w` over sum of `w`, in list order; 0 if the weights add to zero |
| `ecp-share-at-least values threshold` | the share at or above the threshold |
| `ecp-gate values threshold` | 1 where the partner's state is at least the threshold, else 0 |
| `ecp-scale-by-partner amount state reference` | `amount * min(1, max(0, state / reference))` |
| `ecp-assign-partners sources targets k` | for each source in who order, `k` different random targets: a list of `[source target]` (draws) |

```
foreach ecp-assign-partners suppliers customers 3 [ p -> ask first p [ create-supply-to last p ] ]
ask suppliers [
  let liq ecp-partner-values out-link-neighbors [ c -> [liquidity] of c ]
  if ecp-share-at-least liq 50 >= 0.5 [ ... ]
]
```

## 3. A true and a reported payoff in the observe step

A firm that misreports earns a true payoff and shows a reported one. A learning rule given the
reported payoff learns from the misreport (the behavior library's satisficing aspiration,
prospect-theory reference point and Q-learning all learn from the one payoff they are given).
**Constructed.** `ecp-payoff-record true reported basis` keeps both and **documents the learned
one**: basis `"true"` learns from the true payoff, `"reported"` from the reported one, and any other
basis is an error. The model passes `ecp-learned-payoff rec` to its learning rule and keeps `rec`
for its output.

| Reporter | What |
| --- | --- |
| `ecp-payoff-record true reported basis` | the list `[true reported learned basis]` |
| `ecp-true-payoff`, `ecp-reported-payoff`, `ecp-learned-payoff rec` | the three payoffs |
| `ecp-payoff-gap rec`, `ecp-total-gap recs` | reported minus true; the gaps added in list order |
| `ecp-percent-of x baseline` | `100 * x / baseline`, so money-size payoffs fit rules whose parameters assume payoffs near 1 to 100 |

## 4. Credit-chain bankruptcy and propagation (Battiston et al. 2007)

Source: Battiston, S., Delli Gatti, D., Gallegati, M., Greenwald, B., & Stiglitz, J. E. (2007).
Credit chains and bankruptcy propagation in production networks. *Journal of Economic Dynamics and
Control*, 31(6), 2061-2084.

The model: firms in levels, goods flowing down and money flowing up on full trade credit. A firm is
paid only after its customers, and a bankrupt firm pays nothing that period (p. 2066), so a
customer's failure cuts the supplier's paid output (eq. 13) and can fail the supplier in turn.

| Reporter | What | Source |
| --- | --- | --- |
| `ecp-bat-parameter name` | the section 4.1 parameters (p. 2076): `delta-p` 0.2, `q` 0.02, `c-s` 0.35, `c-r` 0.35, `tau` 3, `a-init` 1, `y-init` 1, `a-entry-share` 0.1, `b` 0.2, `rho` 0.97, `theta` 1 (p. 2071); scenario 3 (p. 2081): `eta-loc` 1.25, `eta-glob` 0.75 | published |
| `ecp-bat-prices n delta` | `n` prices uniform on `[1 - delta, 1 + delta]` (draws) | published |
| `ecp-bat-costs cs cr qs us ys expected-output` | eqs. 9-12: `[supply resource total]` | published |
| `ecp-bat-profit price paid cost` | eq. 13: `u * Y(paid) - C` | published |
| `ecp-bat-net-worth a profit rho` | eq. 14: `rho * A + profit` | published |
| `ecp-bat-bankrupt? profit a b` | eq. 15: `profit / A < -b`; `A <= 0` is bankrupt | published; the `A <= 0` rule constructed |
| `ecp-bat-critical-price a cost paid b` | the critical price `u* = (-b A + C) / Y(paid)` | published |
| `ecp-bat-bankruptcy-probability ustar delta` | eq. 27: `(u* - 1 + delta) / (2 delta)`, held to 0..1 | published; the clamp constructed |
| `ecp-bat-critical-price-adaptive cs cr b theta` | eq. 29: `(c-r - b / theta) + c-s` | published |
| `ecp-bat-chain a u flows levels own-costs cs b` | one period of a chain, settled from the highest level down; per firm `[paid revenue cost profit bankrupt?]` | constructed, from eqs. 13 and 15 |
| `ecp-bat-next-net-worths a results rho`, `ecp-bat-failures results` | eq. 14 for every firm; the number of failures | published / constructed |

The paper's structural result is why `ecp-bat-chain` has the shape it has: with anticipated payments
and instant adaptation the critical price (eq. 29) is the same for every firm and there is no
propagation; delayed payments give upward propagation (pp. 2073-2074). The chain implements the
delayed-payments case.

**Not included.** Inactivity of a failed firm for `tau` periods and its replacement by a firm with
entry net worth `a-entry-share` of the mean (pp. 2066, 2070): the model decides what a failed firm
becomes. Also not included: eq. 16 (non-adaptive resource costs),
the order rules (eqs. 17-19), the growth condition (eqs. 20-24; **[V]** the right-hand side of eq. 24
was not legible and was not read), eqs. 26 and 28, and 30 as separate forms (only the critical
price, eqs. 27 and 29 are written), the production-failure shock `q`, and the interest-cost feedback
of eq. 32 (the parameters `eta-loc` and `eta-glob` are listed only). The paper uses no data and does
not calibrate to real firms.

## 5. Collateral-constrained borrowing, and the lender's capital-adequacy rule

Sources: Kiyotaki, N., & Moore, J. (1997). Credit cycles. *Journal of Political Economy*, 105(2),
211-248 (read from the scanned PDF; pp. 213 and 216-227). Arslan, I., Caverzasi, E., Gallegati, M.,
& Duman, A. S. (2016). Long term impacts of bank behavior on financial stability: an agent based
modeling approach. *Journal of Artificial Societies and Social Simulation*, 19(1), 11 (section
numbers, since JASSS is html).

| Reporter | What | Source |
| --- | --- | --- |
| `ecp-km-limit q-next k r haircut` | eq. 3 (p. 218), `R b <= q' k`, with the transaction cost `tau` of footnote 10 (p. 221): `(1 - haircut) q' k / R` | published |
| `ecp-km-allows? b r q-next k haircut` | `R b <= (1 - haircut) q' k` | published |
| `ecp-km-price-capitalized u r` | eq. 13a (p. 222), `(R - 1)/R q* = u*`: `q = R/(R-1) u` | published form; use as a one-line collateral price constructed |
| `ecp-km-user-cost q q-next r` | eqs. 7 and 12: `u = q - q'/R` | published |
| `ecp-km-demand a q q-next r k-prev b-prev` | eq. 7 (p. 220): `[(a + q) k(-1) - R b(-1)] / (q - q'/R)` | published |
| `ecp-km-persistence eta r` | eq. 16 (p. 226): `1 / (1 - eta / (R (1 + eta)))` | published |
| `ecp-km-response delta eta r` | eq. 18 (p. 226) | published |
| `ecp-arslan-parameter name` | Table 5: `car-star` 0.12 (minimum legal capital adequacy ratio), `recovery` 0.5, `lqlim` 0.4 | published, **[V]** |
| `ecp-car-capacity capital loans car-star` | capital / CAR* minus loans (eq. 13, section 2.12) | published, **[V]** |
| `ecp-credit-request target ceiling debt due` | `max(0, min(target, ceiling) - (debt - due))`; with no ceiling it is Arslan's eq. 6 (section 2.4) | published (eq. 6) **[V]**; the ceiling constructed |
| `ecp-lending-pool capacities cap` | the non-negative capacities added, held to `cap` | constructed |
| `ecp-pro-rata requests pool` | each request in full if the pool covers them, else times pool / total | constructed |
| `ecp-loss-given-default exposure recovery` | `(1 - recovery) * exposure` | constructed use of Arslan's recovery rate **[V]** |

The collateral constraint limits each borrower; the capital-adequacy rule limits each lender, and
so the pool. They are separate: a model can use either. Arslan's numbers (CAR* 0.12, RR 0.5, lqlim 0.4 in Table 5; eq. 13 in section
2.12; eq. 6 in section 2.4) are **[V]** until read in the paper itself. Not
included: the liquidity-bankruptcy test (eq. 10, read as `|liq/Y| > lqlim`, with an absolute value
that looks odd and is to be checked), Arslan's interest-rate rules (eqs. 11-15, whose printed
forms were unclear), and Kiyotaki and Moore's credit-chain section (III on), which was not read.

## Checks

- `tests/economics.rs`, always run: the catalog names exactly the reporters the file has (and their
  arguments), every name starts `ecp-`, the three drawing reporters are the only ones marked, the file
  declares nothing and uses none of `^`, `exp`, `ln`, trigonometry, `sum`, or `mean`, it parses, and
  applying it twice changes nothing.
- NetLogo 7.0.4 through the bridge (ignored by default; run with `-- --ignored --test-threads=1`):
  the file compiles in a host model; 1186 cases in `tests/economics_fixtures/cases.tsv`, made by the
  independent Python reference `economics_ref.py` (which never reads the NetLogo file), come out
  identical to the last bit; the reporters in them draw no random numbers; bad inputs are errors;
  the random reporters are deterministic from the seed and in range; ties read the other side's
  state; the learned payoff is the one the basis names; a failure propagates up a hand-worked chain
  as the paper describes; the collateral constraint binds at its limit; eqs. 16-18 agree with each
  other; the pro rata shares sum to the pool.
- `tests/economics_fixtures/SHA256SUMS` lists the hashes of the fixtures and the reference.

## What it is not

It is a set of parts for a model to assemble, not a model: there is no market clearing, no land
price dynamics, no network generator, and no simulation of the whole of any of the papers. The
published forms are single equations and relations; where the papers have more, the page says so
above. The constructed forms are marked as such and have no support from the papers beyond the
form they build on.
