# Comparison with the irrigation GABM model

The irrigation game in this folder's parent is written from the paper. The irrigation GABM model
(GPL-3.0, a derivative of CoMSES 4488) reproduces the original's published
results exactly. The two are compared **as running programs**: this folder drives the GABM model
through its documented settings (`scenario`, `player-types`, `messaging-mode`, `vision`,
`num-rounds`) and the reporters its README names (`efficiency`, `inv-list`, `harvest-list`,
`gini-inv`, `gini-ext`), headless in NetLogo 7.0.4. **Nothing of its code was read.**

| File | What it does |
|---|---|
| `gabm_run.py` | Plays games on the GABM model and returns each round's canal level, investments, tokens from water and the two Gini coefficients |
| `my_run.py` | The same, for this model |
| `compare_rules.py` | Deterministic players: one game, every number, exactly. Random and mixed players (random draws in a different order in the two programs), and conditional cooperation and social values: N games each, a two-sample z for every per-round, per-position mean. Writes `results.md` |
| `selfish_rule_probe.py` | Finds how the GABM model breaks a selfish player's ties, by watching its investments at many canal levels |
| `results.md` | The last full run |

"Same seeds and decisions": the deterministic players make no random draws, so seeds do not
matter; the random players draw in different orders, so the same seed gives different games, and
they are compared over many games instead. Scripted decisions, which would test the water step with
arbitrary choices, are checked against `tests/reference.py`, a third implementation written from
the paper.

## What the probing settled, where the paper is silent

- A selfish player with two equally good investments invests the larger.
- A cooperative player rounds a fraction of a token up (checked against the paper's own figure: five
  cooperative players average 196 tokens, the social optimum, only when rounded up).
- Under the limited treatment a cooperative player divides what the canal needs by the players it
  can see (itself and its neighbors), not by five.
