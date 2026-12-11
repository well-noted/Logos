# Irrigation Game: a replication of Janssen and Baggio

The five-player irrigation game of Janssen and Baggio (2017), written from the paper, with Logos's
behavioral paradigms as players and tournaments between them, players that ask a model for a
probability over each option, and a drawing of the canal. The model's Info tab says what each rule
is, how each rule the paper leaves open was settled (by the paper or by probing a running
program, with the numbers), and how to run a tournament.

| File | What it is |
|---|---|
| `irrigation-game.nlogox` | The model. Opens in NetLogo 7.0.4 and in Logos |
| `behavior.nls` | The behavior library for the five players, generated (see `src/behavior.toml`) |
| `logos-llm.nls`, `logos_llm.py`, `logos-llm.toml` | The Logos LLM bridge, copied beside the model so NetLogo finds it, and the model players' two questions. A test keeps the two copies identical to `crates/logos-llm/bridge` |
| `src/` | The model's code (`code.nls`), the Info text (`info-body.md`), the behavior settings and the widgets the library wires in |
| `tools/build_model.py` | Builds the `.nlogox` and copies the library and bridge beside it from `src/`. Edit `src/`, never the `.nlogox`, then run it |
| `tools/gen_behavior.py` | Makes `src/behavior.toml` and `behavior.nls` with the library's own generator, headless, through `logos mcp` (`tools/mcp_call.py`) |
| `tools/nlrun.py`, `tools/batch.py` | Run an experiment, or a batch of games with given settings, headless in NetLogo 7.0.4 |
| `tools/same_numbers.py` | Compares a BehaviorSpace table from NetLogo with one from Logos's native engine, every value |
| `tools/stand_in_decider.py` | A stand-in decision API on 127.0.0.1, for the tests of model players: no model, no network |
| `tests/` | The rules against `reference.py` (written again from the paper), the paradigms, the model players, the view, and the bridge copies |
| `compare/` | The check against irrigation-gabm (GPL-3.0) run as a separate program through its documented settings; no code of it is here (see its README and `results.md`) |

## Run the tests

```
python -m unittest discover -s examples/irrigation-game/tests -v
```

They need NetLogo 7.0.4 (set `NETLOGO_HOME` and `JAVA_HOME` if it is elsewhere) and skip without
it. Same numbers in NetLogo and Logos, for a tournament:

```
python tools/nlrun.py irrigation-game.nlogox tournament-full nl.csv
logos run tournament-full . --engine native --out native
python tools/same_numbers.py nl.csv native/table.csv
```

## The paper's figures, as data

`data/paper-figures/` holds the numbers read from the figures of Janssen and Baggio (2017) and its Appendix (the human data of the 44 groups, averaged by treatment, and the models' per-round curves), each with a `.dictionary.toml` that gives the citation, the figure and page, the columns, the reading error and the credit. The values are credited to the authors, who hold the data; no page images are included. `compare/digitize_figures.py` and `compare/digitize_supplement.py` show how they were read from the vector drawings of the PDFs. The model does not read these files.

## Where it comes from, and the license

Written from Janssen and Baggio (2017), *Journal of Environmental Psychology* 52: 194-203. The
original model (CoMSES 4488) is GPL-3.0; no code of it, or of the irrigation GABM model derived
from it, was read to write this one, so this folder is under the repository's own license (MIT or
Apache-2.0). The two are compared only as running programs.
