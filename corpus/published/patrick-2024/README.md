# Patrick 2024: three small hunting and trade models, Inuit Nunangat

From Patrick (2024), doi 10.5334/jcaa.149. NetLogo 6.2.2 files, no extensions, no file I/O.

| File | Model |
|---|---|
| `localhuntingmodel.nlogo` | four hunters and ten seals on a 141 by 141 world; hazards and hunting success |
| `MultipleSledsModel.nlogo` | a trading party with several sleds on a 328 by 41 world, one tick per two kilometers |
| `DifferingDistanceModel.nlogo` | the same journey over differing distances, one tick per kilometer |

Each has a `setup`, a `go` and one monitor. Compared with NetLogo 7.0.4 on 2026-11-15 (see `../compare/`): the table of every monitor and global value at every step is identical on the native engine (machine code on and off) and on the NetLogo engine: 300 steps seed 7 (local hunting), 330 steps seed 42 (sleds), 350 steps seed 42 (distance).
