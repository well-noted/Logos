# Comparison with the irrigation GABM model

Two separate programs, NetLogo 7.0.4. Deterministic rows: one game, every number, per round and position. Statistical rows: 1000 games each; the largest |z| of the per-round, per-position means (the difference over its standard error) over all cells, and how many cells exceed 3 (by chance, about 1 in 400).

| Players | Treatment | Check | Result |
|---|---|---|---|
| selfish | full | exact, one game | largest difference 0 |
| selfish | limited | exact, one game | largest difference 0 |
| cooperative | full | exact, one game | largest difference 0 |
| cooperative | limited | exact, one game | largest difference 0 |
| random | full | 130 cells | worst |z| = 2.86 (inv2, round 10); 0 above 3 |
| random | limited | 130 cells | worst |z| = 3.03 (infra, round 7); 1 above 3 |
| mixed | full | 130 cells | worst |z| = 2.08 (inv1, round 2); 0 above 3 |
| mixed | limited | 130 cells | worst |z| = 3.80 (gini_inv, round 8); 2 above 3 |
| cc | full | 130 cells | worst |z| = 11.18 (inv4, round 2); 17 above 3 |
| cc | limited | 130 cells | worst |z| = 37.82 (tok4, round 6); 106 above 3 |
| sv | full | 130 cells | worst |z| = 16.35 (gini_tok, round 9); 49 above 3 |
| sv | limited | 130 cells | worst |z| = 50.16 (tok4, round 6); 101 above 3 |

Open: `cc` under `limited` (the other program's player starts cooperating in round 3, this model's in round 2; line-up distance 8.4, `lineups.md`) and `sv` under `limited` are **not matched**, and `sv` and `cc` under `full` are close but not matched. irrigation-gabm is itself a replication of the original: where the paper's stated rules or its human data decide a behavior, they win over what a probe of it shows.
