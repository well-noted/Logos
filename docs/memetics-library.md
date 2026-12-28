# Memetics library (cultural-transmission rules)

The memetics library writes the **update rules of cultural-transmission models** into a NetLogo
model as plain NetLogo 7.0.4 reporters: the copying core that the models of the Memetics category
share. "Memetics" here means cultural transmission (how ideas, words, practices, and opinions are
copied, mutate, compete and die out). It does not mean memetic algorithms, which are
hill-climbing hybrids of genetic algorithms.

It is a library of the same family as the noise-color library (`docs/noise-color-library.md`) and
the fire-spread library, with the same shape: no settings file, one generated file
(`memetics.nls`), one include. It adds no variables, sliders, or breeds. Every name it defines
starts `meme-` and every argument and local starts `m-`.

It is a **paradigm layer under the models**, not a model: each rule takes the state of the
population as arguments (a list of variants, of cultures, of word inventories, of opinions) and
reports the new state, so a Memetics model keeps its population in agents and calls the rules for
the update.

All rules were written fresh from the published papers. No NetLogo or other model code was read or
copied: the list of sources flags several (the Axelrod model on CoMSES, the
Acerbi-Mesoudi tutorial code) as GPL and they were never opened.

## Sources, and how far each was checked

Every DOI in the source list was checked against Crossref. The
catalog (`memetics.list`) carries the same mark on each reference: **doi checked** (a DOI the survey
resolved), **listed in the survey** (no DOI, the open JASSS papers), or **from memory**. The page
ranges and titles are from memory throughout and are to be checked before an Info tab uses them.

| Source | Used for | Mark |
| --- | --- | --- |
| Bentley, Hahn & Shennan 2004, *Proc. R. Soc. B* 271, 1443; Hahn & Bentley 2003 | random copying as the cultural null model | doi checked |
| Wright 1931; Fisher 1930; Moran 1958; Kimura & Crow 1964; Ewens 1972 | the sampling rules and their theory | from memory |
| Eerkens & Lipo 2005, *J. Anthropol. Archaeol.* | copying error | from memory (no DOI in the survey) |
| Boyd & Richerson 1985 (book); Henrich & Boyd 1998, *Evol. Hum. Behav.* 19, 215; Acerbi & Bentley 2014, *Evol. Hum. Behav.* 35, 228 | the transmission biases | doi checked (book: listed) |
| Axelrod 1997, *J. Conflict Resolut.* 41, 203; Klemm et al. 2003, *Phys. Rev. E* 67, 045101; Castellano, Fortunato & Loreto 2009, *Rev. Mod. Phys.* 81, 591; Nguyen et al. 2021, *JASSS* 24(4), 5 | dissemination of culture, its published targets | doi checked; Axelrod's own region counts are from memory and not used |
| Steels 1995; Baronchelli et al. 2006 (*Phys. Rev. E* 73, 015102 and *J. Stat. Mech.* P06014); Baronchelli, Loreto & Steels 2008 | the naming game | the PRE paper doi checked; the others from memory |
| Deffuant et al. 2000, *Adv. Complex Syst.* 3, 87; Hegselmann & Krause 2002, *JASSS* 5(3), 2; Urbig, Lorenz & Herzberg 2008, *JASSS* 11(2), 4; Meadows & Cliff 2012 | bounded confidence | doi checked / listed; Meadows & Cliff from memory |

## Where it lives

- `crates/logos-capabilities/src/memetics.rs`: the catalog, the include and file writer, and the
  capabilities `memetics.list`, `memetics.read`, and `memetics.apply`.
- `crates/logos-capabilities/src/memetics.nls`: the NetLogo code, the file written to a model. Its
  header states every rule and its draws.
- In a model's folder: `memetics.nls` and `__includes [ "memetics.nls" ]` in the model's code. The
  file's locals that clash with the model's own names are renamed when it is written, as the other
  libraries' are. Export treats it as the feature `memetics-library`.

## Random numbers (the convention every group follows)

Every rule that draws takes its numbers from **the caller's generator**: `random-seed` before the
call fixes the result, and the library never runs in `with-local-randomness`. The draws are a
plain sequence of `random-float 1` values: **every discrete choice is `floor (u * n)` of one draw**
(`meme-pick-index n`), never `random n`, and every probability test is `u < p`. So a rule's draws
are a sequence of doubles that any program can replay, and each group below states them in order.
The one exception is the copying error, which draws one `random-normal 0 1` (NetLogo's polar
method, whose cached second value is part of the generator's state).

Draws are sometimes conditional (a successful mutation test ends that agent's draws); the groups
say so. Every sum is a running total in list order, never `sum` or `mean`. The only operations are
arithmetic, `floor`, `abs`, and comparison: no `^`, logarithm, exponential or trigonometry, so the
numbers do not depend on a platform's maths library.

## (a) Neutral copying with mutation

Sources: Wright 1931, Fisher 1930 (generation-by-generation sampling), Moran 1958 (one at a time),
Kimura & Crow 1964 (infinite alleles), Ewens 1972; as cultural copying, Hahn & Bentley 2003 and
Bentley, Hahn & Shennan 2004; copying error, Eerkens & Lipo 2005.

**Rules.** A variant is any comparable NetLogo value; a new variant is the next whole number,
`m-next`, which the caller passes in and gets back (infinite alleles: a mutant is never seen
before).

- `meme-wf-step variants mu next`: one Wright-Fisher generation. Each of the n agents of the new
  generation, in turn, invents a new variant with probability mu, or copies one agent of the **old**
  generation chosen uniformly with replacement. Reports `(list new-variants next)`.
- `meme-moran-step variants mu next`: one agent, chosen uniformly, is replaced by a new variant
  (probability mu) or by a copy of an agent chosen uniformly (possibly itself).
- `meme-copy-error value abs-sd weber`: the copy of x is x + z (s + w |x|), z a standard normal, s a
  fixed error size, w a Weber fraction (error that grows in proportion to the value).
  `meme-wf-step-values values abs-sd weber` makes a Wright-Fisher generation of numbers, each
  copied with that error. This is the least committal reading of Eerkens & Lipo (the form is to be
  checked against the paper).

**Draws.**

- `meme-wf-step`, per new agent: `u1`; if `u1 < mu` the agent is a mutant and draws no more;
  otherwise `u2` and the parent is old agent `floor (u2 n)`. Between n and 2n draws.
- `meme-moran-step`: `u1`, the agent that dies is `floor (u1 n)`; `u2`, a mutant if `u2 < mu`;
  otherwise `u3`, the source is `floor (u3 n)`. Two or three draws.
- `meme-copy-error`: one `random-normal 0 1`. `meme-wf-step-values`: per new agent, `u` for the
  parent `floor (u n)`, then one `random-normal 0 1`.

**Targets** (ensembles; none is a claim about one run). The tests check them with the tolerances
stated.

- A variant at frequency p0, no mutation, fixes with probability p0. Test: 200 replicates, n = 20,
  p0 = 0.3, within 0.08 of 0.3.
- Mean heterozygosity (1 minus the sum of squared frequencies) in the long run is
  (1 - 1/n)(1 - F), F = (1-mu)^2 (1/n) / (1 - (1-mu)^2 (1 - 1/n)), about 1 - 1/(1 + 2 n mu).
  Test: n = 50, mu = 0.02, within 0.03 of 0.660 (`meme-wf-expected-heterozygosity`).
- Ewens' expected number of variants, the sum over i from 0 to n-1 of theta / (theta + i), with
  theta = 2 n mu (`meme-ewens-expected-variants`). Test: same replicates, within 0.7 of 7.04.
- Copying error alone, additive error of sd s: the variance of the population settles at about
  s^2 (n - 1) (two lineages coalesce in n generations on average, each adding s^2 a generation).
  This is derived here, not quoted from the paper. Test: n = 30, s = 1, within 7 of 29.
- Bentley et al.'s power-law tails of the variant-frequency distribution are a result of the
  model that uses these rules, not of one step (not tested here).

## (b) Transmission biases

Sources: Boyd & Richerson 1985; Henrich & Boyd 1998 (the conformity function); Acerbi & Bentley
2014 (the biases with innovation).

**Rules.** A learner sees k demonstrators' variants. With probability s (the strength) it uses the
bias; otherwise it copies one demonstrator chosen uniformly.

- *Conformist*: the variant most common among the demonstrators (ties broken uniformly). For two
  variants and k = 3 the expected frequency of A is p + s p (1-p) (2p-1): Henrich & Boyd's
  conformity function with D = s (`meme-conformist-expected`).
- *Anti-conformist*: the variant least common **among those present** (an absent variant is never
  chosen). For two variants and k = 3: p - 2 s p (1-p) (2p-1). The factor 2 is because an
  unanimous sample has no other variant to pick.
- *Prestige or payoff*: the variant of the demonstrator with the highest value (ties broken
  uniformly). A with the strictly higher value: (1-s) p + s (1 - (1-p)^k).
- *Content*: a demonstrator is copied with probability proportional to its variant's attractiveness.
  If the learner sees the whole population and A is a times as attractive as B:
  (1-s) p + s p a / (p a + 1 - p).
- `meme-bias-choose bias demos vals s` is the **chooser**: one reporter that dispatches on the bias
  name (`meme-bias-names`) and reports the adopted variant. `meme-bias-step` makes a whole
  generation: each agent invents a variant with probability mu or sees k demonstrators of the old
  list and applies the chooser.

**Draws.** Unbiased: one `u`, the demonstrator is `floor (u k)`. The other four: `u0`; if
`u0 >= s` one more draw as unbiased. Otherwise conformist and anti-conformist draw only if
several variants tie (one draw among them, in order of first appearance); prestige draws only if
several demonstrators tie (in demonstrator order); content draws one `u` and takes the first
demonstrator at which the running total of attractiveness exceeds `u` times the total.
`meme-bias-step`, per agent: `u1`, a mutant if `u1 < mu`; otherwise k demonstrator draws, then the
chooser's.

**Targets.** One learner's expected adoption of A (the formulas above). Test: 20000 learners each
(three demonstrators each A with probability p): conformist at p = 0.3 and 0.7 with s = 0.8,
anti-conformist at 0.7 and 0.3 with s = 0.5, prestige at 0.3 with s = 0.6, content (the whole
population as demonstrators, p = 0.25, a = 3, s = 0.9): each within 0.015 of its formula.
Acerbi & Bentley's turnover signature (how fast the top-ranked variants turn over under each bias
relative to neutral copying) needs innovation and a long run, so it belongs to the Transmission
biases model, not this layer.

## (c) Axelrod's dissemination of culture

Sources: Axelrod 1997; Klemm et al. 2003; Castellano, Fortunato & Loreto 2009; Nguyen et al. 2021.

**Rules.** A culture is a list of F traits. A random agent picks a random neighbour; they interact
with probability equal to the share of features on which they agree (`meme-axelrod-overlap`); if
they interact and differ somewhere, the first copies the neighbour's trait on one differing
feature chosen uniformly (`meme-axelrod-interact`). `meme-axelrod-step cultures nbrs` works on a
list of cultures and a list of neighbour-index lists; `meme-axelrod-agent-step agents nbr-fn get
set` makes the **same draws** on agents through a neighbour reporter, a getter and a setter, so
the same seed gives the same result in both. (Beware: `ask` of a whole agentset draws random
numbers itself, to shuffle the order; keep the getter and setter to one agent at a time, as the
library does, and build the neighbour lists outside the stepping loop.) `meme-axelrod-regions` counts connected sets of
identical cultures; `meme-axelrod-active-links` counts ordered neighbour pairs with overlap
strictly between 0 and 1 (zero means frozen).

**Draws.** `u1`, the agent `floor (u1 n)`; `u2`, the neighbour `floor (u2 deg)` (an agent with no
neighbours draws no more); then `u3`, interact if `u3 < overlap` (always drawn); and if they
interact and differ, `u4`, the feature `floor (u4 differing)` among the differing features in
order. Three or four draws.

**Targets.**

- More traits per feature give more surviving regions (Axelrod's "surprising result"): a
  monoculture for small q, nearly as many regions as agents for large q. Test: 6 by 6 grid, F = 5,
  8 replicates each: mean regions 1 at q = 2, increasing through q = 10, 30, and 100, the last at
  least 28 of 36. (Measured by the reference: 1, 5.4, 23.8, 32.5.) Axelrod's own region counts for
  10 by 10 grids are from memory and are not used.
- 30 by 30 grid, F = 5, q = 10: Axelrod's model averages 1.34 +- 0.06 frozen zones and about 74% of
  runs end in a monoculture (Nguyen et al. 2021, the survey's reading; their social-influence
  variant gives 8.0 +- 0.3). About 10^7 steps a run, so **not tested here**: a model checks it with
  `meme-axelrod-agent-step` and `meme-axelrod-regions`.
- Klemm et al.: a critical number of traits q_c, and drift (noise) below a threshold keeps a
  monoculture. From memory, not tested; the noise rule is not in this layer.

The **social-influence variant** is not built: the survey only says that willingness to adopt a
trait "depends on its fit with the wider neighbourhood", which is not a rule.

## (d) The naming game

Sources: Steels 1995 (the language game); Baronchelli et al. 2006 and Baronchelli, Loreto & Steels
2008 (the minimal naming game and its scaling).

**Rules.** Each agent holds an inventory (a list of words, whole numbers). A speaker and a hearer
are chosen. The speaker utters a word chosen uniformly from its inventory (a new word, `m-next`, if
it is empty, and it keeps it). If the hearer knows the word, both keep only that word (success);
otherwise the hearer adds it (failure). `meme-ng-interact` is the pair; `meme-ng-step-mixed inv
next` chooses speaker and hearer from a well-mixed population; `meme-ng-step inv nbrs next` chooses
the hearer among the speaker's neighbours. Time is counted in interactions. `meme-ng-total-words`
(the memory), `meme-ng-distinct-words`, and `meme-ng-converged?` are the observables.

**Draws.** `meme-ng-step-mixed`: `u1`, speaker `floor (u1 n)`; `u2`, hearer `h = floor (u2 (n-1))`,
then `h + 1` if `h >= speaker`; then `u3`, the word `floor (u3 inventory size)` if the speaker's
inventory is not empty. `meme-ng-step`: `u1`; `u2` for the neighbour `floor (u2 deg)`; then `u3`.

**Targets.** Well mixed, the time to convergence and the peak memory both scale as N^1.5; on a
lattice of dimension d as N^(1+2/d); on networks about N^1.4 (Baronchelli et al.; the survey). Test:
10 replicates each of N = 50, 100, 200, and 400, the fitted exponent of the peak memory in
[1.25, 1.65] and of the convergence time in [1.15, 1.65]. These are **finite-size effective
exponents**: the test's own runs give 1.27 (time) and 1.40 (memory), and longer runs of the reference
script (N up to 1600, 6 replicates) gave about 1.3 and 1.45, rising toward 1.5, so a fit slightly
below 1.5 at these sizes is what the rule does, and the window is deliberately wide.

## (e) Bounded confidence

Sources: Deffuant et al. 2000; Hegselmann & Krause 2002; Urbig, Lorenz & Herzberg 2008.

**Rules.** *Deffuant*: two random agents meet; if their opinions differ by less than d, each moves
toward the other by mu times the difference, both computed from the old opinions: x_i + mu (x_j -
x_i) and x_j + mu (x_i - x_j) (`meme-deffuant-pair`, `meme-deffuant-step`). *Hegselmann-Krause*:
every agent at once takes the mean of the opinions within eps of its own, itself included,
|x_i - x_j| <= eps (`meme-hk-update`). `meme-bc-cluster-sizes` and `meme-bc-clusters` count clusters
(a new cluster starts wherever sorted neighbours differ by more than a tolerance).

Only the **plain** versions. The relative-agreement variant is left out: its replication (Meadows &
Cliff 2012) reported results that differ from the original. **This is separate from, and does not
change, the bounded-confidence paradigm of the behavior library** (`behavior.rs`: a damped
Hegselmann-Krause update on agents); the two share no code or names.

**Draws.** `meme-deffuant-step`: `u1`, agent `i = floor (u1 n)`; `u2`, agent `j = floor (u2 (n-1))`,
then `j + 1` if `j >= i`. `meme-deffuant-pair` and `meme-hk-update` draw nothing.

**Targets** (from memory of the papers). With opinions uniform on [0, 1], the number of clusters is
about 1/(2 d) for small d and one cluster for d from about 0.3 up; Hegselmann-Krause gives a
similar count for eps. Test: Deffuant, 100 agents, 6 replicates of 40000 steps, clusters of at least
5 agents: exactly 1 at d = 0.5 and within 1 of 1/(2 d) at d = 0.2 and 0.1 (measured 1, 2.33, 4.83).
Hegselmann-Krause on 100 evenly spaced opinions (deterministic): 1 cluster at eps = 0.3, 2 at 0.2,
and within 2 of 1/(2 eps) at 0.15, 0.1, and 0.05 (measured 3, 4, 8).

## Reporters

See `memetics.list` for every reporter with its arguments, return and whether it draws. The list:
`meme-pick-index`, `meme-uniform-item`, `meme-tie-break`, `meme-as-list`, `meme-in-order-sum`,
`meme-counts`, `meme-richness`, `meme-heterozygosity`, `meme-ewens-expected-variants`,
`meme-wf-expected-heterozygosity`; (a) `meme-wf-step`, `meme-moran-step`, `meme-copy-error`,
`meme-wf-step-values`; (b) `meme-bias-names`, `meme-bias-choose`, `meme-bias-step`,
`meme-conformist-expected`, `meme-anticonformist-expected`, `meme-prestige-expected`,
`meme-content-expected`; (c) `meme-axelrod-overlap`, `meme-axelrod-interact`, `meme-axelrod-step`,
`meme-axelrod-agent-step`, `meme-axelrod-regions`, `meme-axelrod-active-links`; (d)
`meme-ng-interact`, `meme-ng-apply`, `meme-ng-step`, `meme-ng-step-mixed`, `meme-ng-total-words`,
`meme-ng-distinct-words`, `meme-ng-converged?`; (e) `meme-deffuant-pair`, `meme-deffuant-step`,
`meme-hk-update`, `meme-hk-mean`, `meme-bc-cluster-sizes`, `meme-bc-clusters`.

## What the starter set needs beyond this layer

The survey's models 2 to 6 sit on this layer; 1 and 7 to 11 need more or are elsewhere.

| Model | Covered here | Still needed |
| --- | --- | --- |
| 1 Pink noise in conversation | no | the noise-color library (DFA) stays there |
| 2 Neutral copying with mutation | (a) fully, with Ewens and fixation targets | the model: frequency plots, the power-law tail fit |
| 3 Transmission biases | (b) the chooser and the step | Acerbi-Bentley turnover of the top-N list (a measure over time) |
| 4 Axelrod dissemination | (c) the rule, regions, frozen test | Klemm's noise, the social-influence variant (rule unstated), the lattice |
| 5 Naming game | (d) mixed and neighbour-list steps | topology builders (lattice, network) |
| 6 Bounded confidence | (e) plain Deffuant and Hegselmann-Krause | the plots; the relative-agreement variant is excluded |
| 7 Seriation and battleship curves | the neutral drift of (a) only | sampling assemblages over time, time-averaging, a seriation ordering, and its test |
| 8 Demography and cumulative culture | prestige choice and the copying error only | Henrich's skill-loss rule (copy the best with an error from a stated distribution), population size and contact as controls, Powell's density rule |
| 9 Iterated learning | no | a language of meaning-signal pairs, a learner with a bottleneck, a structure measure |
| 10 Gatherer memetic isolation | the Axelrod rule only | migration, within- and between-society exchange, natural and cultural selection, an isolation measure |
| 11 Homebodies and hellraisers | no | a vertical-plus-horizontal transmission recursion with selection (Boyd & Richerson 1985), and its equilibrium |

## Limits

- Lists are rebuilt on every step (NetLogo lists are immutable), so a step costs time in proportion
  to the population. `meme-axelrod-agent-step` changes one agent in place and is the way to run
  large grids.
- The social-influence variant of Axelrod, the relative-agreement variant of bounded confidence,
  network builders, and time-structured transmission (seriation, demography, iterated learning) are
  not here.
- Several citations and targets are from memory (marked in the catalog and above): Axelrod's own
  region counts, Klemm's critical q_c, the naming game's lattice and network exponents, the
  classic genetics papers, the Deffuant and Hegselmann-Krause cluster counts, and the titles and
  page ranges generally. Check them against the papers before relying on them.

## Checks

`crates/logos-capabilities/tests/memetics.rs`, with the independent Python version and its fixtures
in `tests/memetics_fixtures/` (`memetics_ref.py`, which ports NetLogo's own generator, writes
`cases.json`; `SHA256SUMS` lists the hashes).

- Always: the catalog and the file agree both ways (every reporter exists, every name starts
  `meme-`, no variables, breeds, or extensions, no power operator, logarithm, exponential,
  trigonometry, `sum`, or `mean`, only `random-float 1` and `random-normal 0 1` as draws); the file
  parses; the doc mentions every reporter; apply twice changes nothing.
- With NetLogo 7.0.4 (ignored by default, `--ignored --test-threads=1`): the file compiles in a host
  model; **26 fixed random-draw scripts** (each rule, 24 to 300 steps from a seed) equal the Python
  reference **bit for bit**, and after each the **next draw equals the reference's**, so the rule
  took exactly the documented number of draws; the list version and the agent version of the
  Axelrod step give the same result from the same seed; **21 seeded ensembles** (the targets above)
  equal the reference bit for bit and meet their targets within the stated tolerance; the same seed
  gives the same lists; the rules documented as drawing nothing leave the generator where it was;
  misuse (an unknown bias, no demonstrators, strength outside 0 to 1, mismatched lengths) is an
  error.

## Notes

- **Draws as `floor (u * n)`.** All discrete choices use one `random-float 1` instead of `random n`,
   so a rule's draws can be replayed by an independent program. The cost is that these rules do not
   give the same numbers as a model written with `random n` from the same seed.
- **Pink noise's DFA** stays in the noise-color library, not here.
