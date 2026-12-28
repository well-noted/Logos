# QuantWealth library (a grave-wealth index)

The QuantWealth library writes a **grave-wealth index** into a NetLogo model as plain NetLogo
7.0.4 reporters over lists. A grave table is a list of rows (one row per grave, one count per
object type) and a type dictionary is a second table, so the index runs on **any uploaded grave
table**, not on one study's data. The approved radiocarbon sum-calibration and Brainerd-Robinson
methods of the JCAA family are meant to join it later and share the same table-and-dictionary
reading.

It is a library of the same family as the noise-color and fire-spread libraries: a generated
`quantwealth.nls`, a Rust catalog with three capabilities (`quantwealth.list`,
`quantwealth.read`, `quantwealth.apply`), tests, and this page. The method is fixed, so there is
no settings file: applying it writes one file and adds one include. It adds no variables,
sliders, or breeds; the one thing it declares is `extensions [ csv ]`, for the reporter that reads
a CSV file (a model that also declares `csv` compiles too).

## What it computes

**Level A, the general index** (the 2025 data-driven method with the 2026 changes). It needs only
the grave table.

- `TOT+1` of a grave: 1 plus the number of object types present (the grave pit is one symbolic act).
- The **prestige weight** of a type: the mean TOT+1 of the graves with an adult that have the type.
  A type only non-adult graves have takes their mean (flagged child-only); a type no grave has
  weighs 0. "Presence" means a count above 0.
- `prestige_total` = 1 plus the weights of the types present. `count_bonus` = the sum over present
  types of (sqrt count - 1), so a necklace of 500 beads does not dominate. `combined_total` = their
  sum.
- Several burials: each value is divided by the number of adults, or by the number of non-adults
  if the grave has none.
- The **unbiased Gini** of a group, `((2S)/T - (n+1)) / (n-1)` on the sorted values, and the
  **absolute Gini** (the Gini times the mean). Graves with an adult and the other graves are
  separate groups.

**Level B, the six-measure sum** (the 2026 Bohemian recipe as read). Per grave: `prestige`
(Level A's `prestige_total`), `skill` (the sum of count times skill-weighted hours), `scarcity`
(the sum over present types of N / n_t), `travel` (the sum of count times weighted travel hours),
`meat` (kilograms), and `depth`; a missing depth takes the median of the others. An inverse
hyperbolic sine, `ln (x + sqrt (x x + 1))`, on the first five; each measure min-max normalized
over the graves given; `wealth6` is the six summed (0 to 6) and `material5` the first five (the
non-adult measure). The choices the paper leaves open are fixed, and the next section says
where the authors' scripts differ.

## Sources

Each was read in the form named. Entries marked *check* could not be confirmed against a
primary copy by this build; see the note under the list.

- Nørtoft, M. (2025). QuantWealth.eu: an online app for easy quantitative wealth and inequality
  studies. SocArXiv preprint, doi:10.31235/osf.io/wzcqy_v1. Title and author are from the
  preprint's text (the single author, Mikkel Nørtoft, ORCID 0000-0002-8936-557X); the **DOI is as
  given in the preprint's text and was not resolved** (*check*). The 2026 paper cites a later
  version (v3).
- Nørtoft, M. (2022). A new framework for quantifying prehistoric grave wealth. *Journal of
  Computer Applications in Archaeology*, 5(1), 123-139. doi:10.5334/jcaa.86. Confirmed by the
  preprint's reference list. Article CC BY 4.0, code MIT, data CC0.
- Nørtoft, M., & Rohrlach, A. B. (2026). Cooperation and Competition: Changes in Wealth, Power, and
  Patrilines in the Czech Corded Ware Culture. *Journal of Neolithic Archaeology*, 28, 215-263.
  doi:10.12766/jna.2026.7. CC BY 4.0. The DOI did not resolve when the definition was written, so
  the definition comes from the paper's pages (*check the DOI*).
- The paper's supplement and R scripts, Zenodo doi:10.5281/zenodo.23882268 (CC BY 4.0). Read for the
  points listed below; the pipeline was not rerun.
- Bandyopadhyay, S. (2018). The absolute Gini is a more reliable measure of inequality for time
  dependent analyses (compared with the relative Gini). *Economics Letters*, 162, 135-139.
  doi:10.1016/j.econlet.2017.07.012. From the preprint's reference list.
- Oka, R., Ames, N., Chesson, M. S., Kuijt, I., Kusimba, C. M., Gogte, V. D., & Dandekar, A. (2018).
  Dreaming beyond Gini: methodological steps toward a composite archaeological inequality index.
  In T. A. Kohler & M. E. Smith (Eds.), *Ten Thousand Years of Inequality* (pp. 67-95). University
  of Arizona Press. From the preprint's reference list; the composite index itself is not built.

Page numbers quoted in the choices below (p. 227-233) are the 2026 paper's printed pages as
recorded in the shared definition; they were not rechecked against the paper for this page.

## Where it lives

- `crates/logos-capabilities/src/quantwealth.rs`: the catalog, the include and file writer, and
  the capabilities `quantwealth.list`, `quantwealth.read` and `quantwealth.apply`.
- `crates/logos-capabilities/src/quantwealth.nls`: the NetLogo code, which is the file written to
  a model. Its header states the method and the order of every sum.
- In a model's folder, next to the model: `quantwealth.nls` and `__includes [ "quantwealth.nls" ]`
  in its code. The file's locals that clash with the model's own names are renamed when it is
  written. Every name the file defines starts `qw-`.
- The feature id for the export is `quantwealth-library`; the export carries the file.

## Reading a table: columns, mapping and the dictionary

A table is a list of rows, the header first (what `csv:from-file` gives; `qw-read-table path`
calls it). The reporters name columns by **role**:

| Role | Default column | Table | Meaning |
| --- | --- | --- | --- |
| `id` | `grave_id` | grave | unique id (required) |
| `phase` | `phase` | grave | phase name, for `qw-where-phase` (optional) |
| `n-adults`, `n-nonadults` | `n_adults`, `n_nonadults` | grave | individuals in the grave; with neither column every grave is one adult |
| `depth` | `grave_depth_cm` | grave | Level B; blank is missing |
| `meat` | `meat_kg` | grave | Level B; blank is 0 |
| object columns | `obj_<type>` | grave | a count per type, blank is 0 |
| `type`, `skill`, `travel` | `type`, `skill_hours`, `travel_hours` | dictionary | one row per type, in the order of the object columns |

`qw-default-mapping` and `qw-default-type-mapping` are lists of `[role column-name]` pairs; a
model with other column names passes its own list. The object columns are the dictionary's type
names with a prefix (`qw-type-headers types prefix`) or every column that starts with the prefix
(`qw-prefixed-headers table prefix`).

**A NetLogo model cannot read a `.dictionary.toml`.** The mapping list and the type-dictionary
table do that job for this module; the TOML that Logos keeps beside a data file (description,
source, licence, one entry per column) stays documentation and is not read by the reporters.
How the app should turn a TOML into a mapping is a question in the build report.

A grave is the list `[id phase n-adults n-nonadults depth meat counts]`. `qw-graves` builds
them: a blank count is 0, a **negative or fractional count, a non-numeric cell, or a grave with
no individual is an error that names the grave** and is never rounded.

## Reporters

| Reporter | Returns |
| --- | --- |
| `qw-read-table path` | the rows of a CSV file |
| `qw-types dict-table dict-mapping` | the dictionary as `[type skill-hours travel-hours]` rows |
| `qw-type-headers types prefix`, `qw-prefixed-headers table prefix` | the object column names |
| `qw-graves table mapping type-headers` | the graves |
| `qw-where-phase graves phase` | one phase's graves (for phase-specific weights) |
| `qw-tot1s graves`, `qw-type-weights graves`, `qw-childonly-flags graves` | TOT+1, the weights, the child-only types |
| `qw-level-a graves` | per grave `[tot1 prestige-total count-bonus combined-total]` |
| `qw-level-a-with graves weights` | the same with given weights |
| `qw-gini xs` | `[n gini mean absolute]`; gini and absolute are `false` when undefined |
| `qw-group-ginis graves values` | the `qw-gini` result for graves with an adult, then for the others |
| `qw-measures-b graves types` | the six raw measures per grave |
| `qw-ihs x`, `qw-min-max xs` | the transform and the normalization |
| `qw-level-b graves types` | per grave `[wealth6 material5]` |
| `qw-result-rows-a graves`, `qw-result-rows-b graves types` | rows for `csv:to-file` |

A short use:

```
set types qw-types (qw-read-table "types.csv") qw-default-type-mapping
set graves qw-graves (qw-read-table "graves.csv") qw-default-mapping (qw-type-headers types qw-default-prefix)
let a qw-level-a graves
let g qw-group-ginis graves (map [ r -> item 3 r ] a)   ;; combined_total: [adults non-adults]
```

## The arithmetic and the checked numbers

Every sum is one running total in a stated order (graves in table order, types in column
order); `sum`, `mean`, and `^` are never used. The only functions are `sqrt` (correctly
rounded) and `ln`. The definition numbers each choice C1 to C24; the ones the numbers depend on:

- C2: no library `sum` or `mean`; C3: table and column order; C4/C5: a blank count is 0, a
  bad count is an error; C6: a grave is adult-containing if `n_adults > 0`.
- C7 to C10: the weight is the mean of TOT+1 over adult graves (child-only types over
  non-adult graves); C11: phase-specific weights come from passing one phase at a time;
  C12: weights use the undivided TOT+1.
- C13/C14: `prestige_total` starts at 1.0; `combined_total` adds the count bonus; C15: each value
  divided once by the adults (non-adults if none).
- C17 to C21: the Gini sorts ascending, S and T are running totals, the formula is evaluated as
  `((2 S) / T - (n + 1)) / (n - 1)`, undefined for n < 2 or T <= 0 and not clipped; mean is
  T / n.
- C23/C24: Level B normalizes over the graves given and does **not** transform depth.

**`ln` is fdlibm's log.** The Java `StrictMath.log` NetLogo uses and the engine's `strict::log`
agree on 2645 probe values (`tests/quantwealth_fixtures/ln-probe.csv`, built by the reference
script's fdlibm port), including the argument-reduction branches near 1, subnormal and maximal
doubles; the platform's `f64::ln` differs on some of them, which is why the engine port is the
one to use in Rust. No `^` is used where the reference used exact operations.

The fixture is the definition's sixteen graves and eight types; its numbers are the reference
script's output on 17 significant digits and equal the block in the definition's section 5.4.

## Where the authors' scripts differ

The definition is an explicit, documented contract, not a copy of the authors' R scripts. Read
from the Zenodo scripts (addendum of the definition):

- The scripts weight by **plain TOT, not TOT+1**, put **no +1** in `prestige_total` (a grave with
  no goods gets 0), and round it to two decimals. The paper's p. 228 wording adds the pit "to TOT
  and prestige calculations". This library follows the definition (C8, C13).
- The 2026 prestige has **no count bonus** in the scripts: `combined_total` is the 2025
  preprint's measure, and Level B uses `prestige_total` alone.
- **Scarcity** in the scripts is a grave's share of a material's total per region and phase; Level
  B here uses N / n_t, the 2022 form (rarer is higher).
- **Normalization and division:** the scripts rescale over all adult graves of all regions and
  phases, then divide by the number of adults; here the division comes first (Level A) and the
  normalization is over the graves given.
- **Weights per phase and region:** the scripts compute them per phase and region; pass one
  phase's graves to get them.
- The scripts' composite index is a weighted geometric mean of the Ginis in product form;
  it is not built here.

## Limits

- No bootstrap intervals, composite inequality index, wealth deciles, or lineage statistics.
- The Gini is `false` (undefined) for fewer than two graves or a total of 0, never 0.
- A cell holding a literal `0` is absent, as a blank is; the scripts count any non-blank cell as
  present.
- Several burials follow the 2026 rule (divide by the adults). The 2025 preprint's rule for a
  mixed adult-and-child grave ("an adult with the child adding a point") is not offered.
- The Moravia open data set of the 2022 paper (CC0, in the compendium) is not used: the fixture
  is the definition's constructed one.

## Checks

`crates/logos-capabilities/tests/quantwealth.rs`: the catalog and file (every reporter exists,
every name starts `qw-`, no variables or breeds, one `extensions [ csv ]`, no `^`, `sum`, `mean`
or random numbers in the code), the fixture files against `SHA256SUMS`, apply twice changes
nothing, the export feature row. With NetLogo 7.0.4 (ignored by default,
`--ignored --test-threads=1`): the file compiles in a host whose globals clash with its locals,
with and without the host declaring `csv`; every fixture number equals the reference script's
bit for bit; `ln` equals fdlibm's log on every probe value; three random tables (one with other
column names, 40 to 120 graves) equal an independent Rust version of the definition, whole and
by phase, bit for bit; bad counts are refused; the results write through `csv:to-file`; and no
reporter draws a random number.
