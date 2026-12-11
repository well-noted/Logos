# How the published models were compared with NetLogo 7.0.4

For each of the three models of Patrick (2024), a BehaviorSpace experiment (`experiments/`) runs the model with a fixed seed: setup as `random-seed N setup`, `go` at every step, and every monitor and global recorded at every step, with `random 1000000` as a fingerprint of the random number generator's state. NetLogo 7.0.4 ran each experiment headless; `netlogo-7.0.4-tables/` holds its tables.

| Experiment | Model | Steps | Seed |
|---|---|---|---|
| `local300` | `localhuntingmodel.nlogo` | 300 | 7 |
| `sleds` | `MultipleSledsModel.nlogo` | 330 | 42 |
| `dist` | `DifferingDistanceModel.nlogo` | 350 | 42 |

To repeat a comparison, put the experiment into a copy of the model (NetLogo 7.0.4's `--setup-file` did not accept a separate file here, so the experiment goes inside the model), run it in NetLogo 7.0.4 and with `logos run` on the native engine, and compare the two tables cell by cell. The tables here are identical on the native engine, with machine code on and off, and on the NetLogo engine.
