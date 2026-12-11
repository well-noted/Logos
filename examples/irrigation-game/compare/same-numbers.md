# Same numbers in NetLogo and in Logos

`tools/same_numbers.py` compares a BehaviorSpace table from NetLogo 7.0.4 with one from Logos's native
engine, run by run, every value. It is run by hand:

    logos run tournament-full FOLDER --engine native --out OUT      (and tournament-limited)
    python tools/same_numbers.py NETLOGO_TABLE.csv OUT/table.csv

Each tournament is 50 games for each of the 8 paradigms (400 runs) with 11 values a run.

| Experiment | Runs | Values | Differ | NetLogo | Logos engine |
|---|---|---|---|---|---|
| tournament-full | 400 | 4,400 | **0** | 7.0.4 | native engine with the JIT (`logos-cli`, `--no-default-features --features jit`, no debug info), including the pow, tan, asin, acos, exp, sort-by and redeclaration fixes |
| tournament-limited | 400 | 4,400 | **0** | 7.0.4 | same |

The NetLogo tables are the ones run on the same model file.

The build has no GPU feature (the game does not use it). The model has no players that call a
provider in these experiments; model players are not part of a tournament.

## Model players: record, replay, and NetLogo

`python tools/record_replay.py PATH-TO-logos.exe [games] [rounds]` (run by hand) plays games with five
model players on the native engine against the stand-in decision API (`tools/stand_in_decider.py`, on
127.0.0.1; no provider is called) with `--record-llm`, shuts the stand-in down, replays the recording with
`logos run --replay`, and also plays the same games in NetLogo 7.0.4 (its `py` extension and the bridge)
against the live stand-in. In a run of 3 games of 3 rounds, there were 90 calls
(3 games x 3 rounds x 5 players x 2 decisions); every replayed run gave the recorded results, and the
NetLogo table and the native table agree in all 15 values (0 differ). The replay matches calls by their
position in the recording and the exact request, so the bridge's tag (which uses `ticks`, and `play game`
does not advance it) cannot collide.
