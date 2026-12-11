## WHAT IS IT?

**Irrigation Game: a replication of Janssen and Baggio.** Five players sit along one irrigation canal, from the head (A) to the tail (E). Each round every player decides how many of 10 tokens to invest in the shared canal, and then takes water in order from the head. The canal decays every round and delivers water only if enough has been invested. It is a commons dilemma with unequal positions: the head takes water first, and the tail can lose its water when the head takes too much.

It replicates the game of Janssen and Baggio (2017) and the experiments it models (Anderies et al. 2013; Janssen et al. 2015), and it adds three things: Logos's behavioral paradigms as players, with tournaments between them; players that ask a language or decision model; and a drawing of the canal that shows the water, the gates and the fields.

The model is **written from the papers**, not from the code of the original model (CoMSES 4488, which is GPL-3.0, and was not read). Every rule below comes from the paper's text, its Table 1 and its Figure 1, except the parameters of the `calibration` chooser's corrected set (see below). Where the paper leaves a rule open, this Info says how it was settled, and whether by the paper or by probing a running program.

## HOW IT WORKS

**A round.** (1) Each player gets 10 tokens and invests 0 to 10 of them. (2) The canal's condition (0 to 100) is the level it had at the start of the round plus everything invested; it sets how much water flows per second (Table 1 of the paper: 0 at 45 or less, then 5, 10, 15, 20, 25, 30, 35 and at 81 or more 40 units a second). The supply is 30 units a second, so 66, from which 30 flow, is the level worth reaching. (3) For 50 seconds a player with an open gate takes up to 25 units a second of what reaches it, and the rest flows on to the next player. (4) A player earns the tokens it kept plus the tokens its water is worth (Figure 1: nothing below 150 units, 1 at 150, 4 at 200, 10 at 250, 15 at 300, 18 at 350, 19 at 400, 20 at 500 to 549, then down again to 0 at 900: too much water is as bad as too little).

**The canal.** It starts at 75 in round 1 and loses 25 at the end of every round. Each token adds one point, up to 100. So each player must invest about 5 tokens a round to keep the canal where it is.

**Players.** `scenario` gives every player the same type; `mixed` draws each player's type; `custom` lists a type per position in `player-types`, head first, separated by spaces (`selfish selfish cooperative random random`). Types:

- `selfish`, `cooperative`, `random`, and `mixed` (the paper's null models). *Selfish* invests only if the investment raises its own earnings, expecting everyone upstream to take 500 units and nobody else to invest, and opens the gate until it has 500 units. *Cooperative* invests one fifth of what the canal needs to reach 66 and keeps the gate open until a fifth of the round's water has been taken. *Random* invests a whole number from 0 to 10 and opens or closes the gate by a coin each second. `mixed` takes the shares of selfish, random and cooperative players from Table 4 of the paper (`mix-shares`).
- `cc` (conditional cooperation), **partly checked**, and `sv` (social values), **experimental**: see "How each rule was settled".
- `paradigm`: a player that decides by one of the eight paradigms of Logos's Module Library, chosen in `farmers-paradigm` (random utility, satisficing, prospect theory, Q-learning, cultural imitation, CONSUMAT, bounded confidence, planned behavior). It makes the game's two decisions, the investment (0 to 10) and the water target (the amount at which it closes its gate: 0, 150, 200, 250, 300, 350, 400 or 500), each scored by what it would earn if the others did as they did last round. The players it imitates or compares itself with (its peers) are every other player under `full` treatment and only its neighbors under `limited`; what a peer did last round is read from the peer's own record, and for a player that does not decide by a paradigm that is its investment, the target nearest the water it took, and its earnings. The utilities score an option by what the player would earn if the four others invested as they did last round (the canal's level shows it) and the upstream players take 500 units; the target is scored with this round's water supply. The library's settings are in `src/behavior.toml`; its code, generated, is `behavior.nls`.
- `model`: a player that asks a model for a probability over each option (see "Model players").
- `scripted`: decisions that you give, for tests (`scripted-investments`, `scripted-targets`).

`calibration` chooses the parameters of the `cc` and `sv` players: the paper's printed ones (Tables 2 and 3), or the corrected set (the default). **The corrected set is not in the paper**: the original's authors fixed their code after publication, and the corrected values are in the model description that ships with the original's archive (a document, read for this model; the code was not). `setup` writes the chosen set into the sliders, so to use your own values choose `custom values` first. `coop-rounding` (default up) is explained below.

`treatment`: `full` is the 2010 experiments, in which everyone talks to everyone and sees every gate; `limited` is 2012, where players talk to and see only their neighbors.

## HOW EACH RULE WAS SETTLED

Each line says what the paper gives, what it leaves open, and how this model settled it. irrigation-gabm is itself a replication of the original, so a probe only settles what the paper leaves open: where the paper's stated rules or its human data decide a behavior, they win over what the probe shows. "Probed" means irrigation-gabm, a separate GPL-3.0 program that reproduces the original's published results, was played as a running program through its documented settings and reporters, and its code was not read. The comparison table is `compare/results.md`: 1,000 games for each row, the largest difference of any per-round, per-position mean in standard errors (z), and the number of the 130 cells above 3 (by chance about one in 400).

| Rule | From | How |
|---|---|---|
| The tables of delivery and earnings | The paper (Table 1; Figure 1, read off its picture, with "more than 549 units, the earnings decline") | A Python reimplementation of the rules from the paper agrees with the model on 11 scripted games, exactly |
| Water routing, the decay, the 10 rounds, 5 players | The paper | Same tests |
| Cooperative: a fraction of a token | The paper is silent | Rounded **up**. Check from the paper itself: five cooperative players then average exactly 196 tokens each over ten rounds, the paper's social optimum; rounded to the nearest, the canal stalls at 65 |
| Selfish: a tie between two investments | The paper says it "invests only if the investment leads to more earnings" | The **larger** investment: irrigation-gabm probed over 1,000 rounds at many canal levels invests the larger (two of the three readings fit all 1,000 rounds, the third 900: `compare/lineups.md`) |
| Cooperative: more than 10 tokens needed | The paper: each player has 10 tokens | This model caps every investment at 10. Probed: irrigation-gabm's cooperative player invests more (17 seen, with three selfish players upstream and the canal near 0); the paper's rule wins over the probe |
| Cooperative under `limited`: what "one fifth" means | The paper is silent | The player divides what the canal needs by the players it can see (itself and its neighbors), not by five: probed; the two programs agree in every number of a game |
| Conditional cooperation, `full` | The paper's equations (Section 4.5) | The communication update comes **after** the investment decision, and the extraction update uses **water** units and is 0 when the others took none: probed with a conditional-cooperation player at E among four selfish and then four cooperative players, then with five (the probe's results are in `compare/lineups.md`). The line-ups agree; the five-player group is close, not matched (z up to 11.2, 17 of 130 cells above 3) |
| Conditional cooperation, `limited` | The paper's equations | Not matched (106 cells above 3). Among selfish players the line-up agrees; among cooperative players the other program's player starts cooperating a round later (round 3, not round 2; the line-up distance is 8.4, against 0.04 among selfish players), and the paper's own order was tried too: Section 4.5 puts the communication update **before** the investment decision (then equation 3 right after the investments, equation 2 after the water). That order gives a player that never cooperates under `limited` (line-up distance 8.25) and, under `full` beside selfish players, one that invests every round (17.2), so it does not reproduce the program that reproduces the paper's published fitness; this model updates after the decision, as probed. No reading tried (neighbor-only means, ratios over the visible players, a zero rule for the ratios) moves this model's player there: `compare/lineups.md`. Do not use it to stand for the original's theory |
| Selfish: the water it expects upstream players to leave it | The paper says only that it expects its own earnings from extraction | Each upstream player is taken to collect **exactly** the 500 it wants, not a last second beyond it. **Settled by probing irrigation-gabm's outputs**: with one selfish player at position 2 among random players, the canal levels 46, 47 and 48 gave different investments in the two programs; after this change no level differs at any position (`compare/selfish_levels.py`, `compare/lineups.md`) |
| Social values: the utility | The paper's equations (Section 4.6) | The equations as written (earnings, less alpha times the lead over the others' mean, plus beta times the shortfall); a player is satisfied while the utility is at least `umin` |
| Social values: what an unsatisfied player does | Not in the equations this model was written from | **Settled by probing irrigation-gabm's outputs**, in part against the paper's text (below) (`compare/sv_probe.py`, `sv_paths.py`, `lineups.md`): in the first round a player that does not start satisfied (the fraction `frac-satisfied` do) invests 5 and aims for 300 units, whatever the other settings; later it chooses by a logit (scale `tau`, utilities divided by 10) over investments 1 to 10 and over the targets 0 and 300, and a satisfied player repeats both. The utility scale and the two targets are fitted to the other program's histograms, not read from anywhere. **The paper's equation 5 differs**: a logit over all 11 investments with weight `tau` times the utility. Tried (400 games, `sv` against irrigation-gabm): the paper's form gives 56 cells above 3 under `full` and 82 under `limited`; the form used here 23 and 85. The paper's form is closer in `limited` and further in `full`; the fitted form is kept because the paper does not say what a player assumes in the first round or how its target is chosen, and this is the one that reproduces the other program, which reproduces the paper's published fitness |
| Social values, results | | `full`: 49 of 130 cells above 3 (worst z 16.4), from 101 (76.7) before the probes; `limited`: **not matched**, 101 of 130 cells above 3 (worst z 50.2). `sv` stays **experimental** |

The deterministic players, selfish and cooperative, agree with irrigation-gabm exactly in both treatments (largest difference 0). The random and mixed players use random numbers in a different order, so they are compared over many games: worst |z| 2.08 to 3.80 over 130 cells, with 0, 1, 0 and 2 cells above 3 in the four rows (random full and limited, mixed full and limited).

## THE VIEW

The view draws the canal, left to right from the head, as a ribbon.

- **The river** at the left, where the canal takes its water. HEAD and TAIL are named, with the direction of the water.
- **The canal:** a ribbon whose blue deepens with the water that flows in each stretch each second, with arrows that run with the water (more of them where more flows). Brown means dry.
- **Gates:** the channel from the canal to each field, with a bar that is lifted (white, "open") or across (black, "closed"). Blue channel: open, with water. Pale blue: open, nothing arrives. Gray: closed.
- **Fields:** a bordered field under each player that turns greener with the water collected this round, and turquoise when flooded (more than 549 units), with the units and, below, the tokens earned so far.
- **The bar at the top:** the canal's condition from 0 to 100 over its zones (red to 45, where nothing flows; orange from 46 to 65; green from 66, the full supply), with marks at 46 and 66.
- **Players** stand at their gates. Color says the type: gray random, red selfish, green cooperative, orange conditional cooperation, violet social values, magenta paradigm, yellow model, white scripted.

`show-view?` turns the drawing off. The drawing runs inside `with-local-randomness` and changes no result: a test plays games with it on and off and compares them.

One game of cooperative players, round 0 to round 10, drawn by the model's view: the canal condition bar fills, water runs down the canal, the gates open and close, and the fields turn green.

*One game of five cooperative players (the model's view, default settings), stepped one round at a time from round 0 to round 10. The canal condition rises, water reaches the fields, and the tokens add up.*

One game of five selfish players, round 0 to round 10: nobody invests, the canal stays at 0 and every field stays dry.

*The same, with five selfish players: nobody invests in the canal, so the canal condition stays at 0, nothing flows and the fields stay dry. Tokens come only from what the players kept.*

Round 6 of both games, one above the other: cooperative players (top) with the canal full of water and green fields, selfish players (bottom) with a dry canal.

*Round 6 of each game, from the same two runs.*

## TOURNAMENTS

`tournament-full` and `tournament-limited` (BehaviorSpace experiments in the model) play five players of one paradigm, each paradigm in turn, on the same 50 seeds, and report the mean and Gini coefficient of total earnings, the canal's mean condition, the Ginis of investment and of water tokens, and A's and E's earnings. For mixed line-ups, put `paradigm` beside the paper's types in `custom` and vary `farmers-paradigm`. Run them in NetLogo 7.0.4 or in Logos; the numbers are the same (400 runs of 11 values each, none differing, on a current Logos build: `compare/same-numbers.md`).

## MODEL PLAYERS

A `model` player asks a model two questions a round, "how many tokens do you invest" (11 options) and "at how many units of water do you close your gate" (8 options), and gets back a probability for every option. Logos records the probabilities. The choice is then drawn from them with this model's own seeded random numbers, one draw for each decision, so a recorded run replays exactly. The questions carry the rules, the round's state and what the player can see, and nothing else: no persona, no instruction to cooperate or compete, no forecast of what an option earns, as the people in the experiments were given neutral instructions.

The calls go through Logos's LLM bridge (`logos-llm.nls`, `logos_llm.py`, settings in `logos-llm.toml`), which speaks the decision APIs it knows and can ask a chat model for the same numbers. It needs NetLogo's `py` extension and Python 3 and a key in the environment **only when a game has a model player**; every other scenario opens and runs without Python. No call is made unless you press `setup` with a model player in the game.

## HOW TO USE IT

1. Choose `scenario` (and `player-types` for `custom`), `treatment`, `num-rounds` and `seed`.
2. Press `setup`, then `go` (one round per press; forever for the whole game) or `play game`.
3. `run batch` plays `batch-games` games and fills the `mean-` reporters with the averages by round and position, the form in which the paper compares models.

## THINGS TO NOTICE

- With all `selfish` players, who invests, and for how many rounds? Players D and E never invest.
- With all `cooperative` players, the social optimum is 196 tokens each.
- Under `random` play, how unequal is the water by position?
- Which paradigm keeps the canal at 66 or more? Does the answer change with `treatment`?

A bar chart of the worst absolute z-score over 130 cells for each line-up of players and each information treatment. Selfish and cooperative players match exactly; random and mixed are near 3; the conditional-cooperation and social-values line-ups do not match.

*This model against the other program, from `compare/results.md`: the worst |z| over 130 per-round, per-position means for 1,000 games per line-up (the one-game rows for selfish and cooperative players match exactly and show no bar). The `cc` and `sv` line-ups are the open mismatches stated below.*

## CHECKS

- Rules: `tests/test_game_mode.py` (scripted games against `tests/reference.py`, the rules written again from the paper) and the view test.
- Against irrigation-gabm as a separate program: `tests/test_compare_gabm.py` and `compare/results.md`.
- Paradigms: `tests/test_behavior.py`. Model players: `tests/test_model_hook.py`, against a stand-in decision API on 127.0.0.1.
- Same numbers in NetLogo and in Logos: `tools/same_numbers.py` compares a BehaviorSpace table from NetLogo 7.0.4 with one from Logos's native engine, run by run, every value. It is run by hand, not by a test; the result and the engine it used are recorded in `compare/same-numbers.md`.
- Nothing is called, and no Python started, in a game without model players: `tests/test_model_hook.py`.
- The bridge copies and this Info: `tests/test_files.py`.

## CREDITS AND REFERENCES

Janssen, M. A., and Baggio, J. A. (2017). Using agent-based models to compare behavioral theories on experimental data: Application for irrigation games. Journal of Environmental Psychology 52: 194-203.

Anderies, J. M., Janssen, M. A., Lee, A., and Wasserman, H. (2013). Environmental variability and collective action: Experimental insights from an irrigation game. Ecological Economics 93: 166-176.

Janssen, M. A., Anderies, J. M., Perez, I., and Yu, D. J. (2015). The effect of information in a behavioral irrigation experiment. Water Resources and Economics 12: 14-26.

The original model: Janssen, M. A., and Baggio, J. A., "Effect of communication in irrigation games", CoMSES Computational Model Library, model 4488 (GPL-3.0; not read to write this model).

License: the same as the rest of the Logos repository (MIT or Apache-2.0). The bridge files `logos-llm.nls` and `logos_llm.py` are Logos's own, under the same license.
