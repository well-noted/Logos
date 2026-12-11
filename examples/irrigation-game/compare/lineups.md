# The probes behind the rules settled by watching irrigation-gabm

irrigation-gabm is a separate GPL-3.0 program, played here as a running program through its documented
settings and reporters; its code was not read. Each probe below can be run again.

## The selfish player's tie

`python compare/selfish_rule_probe.py 100` plays 100 games with one selfish player at the head among random
players, so that it meets many canal levels (1,000 rounds), and compares each of its investments with three
readings of the paper's "invests only if the investment leads to more earnings from extraction":

| Reading | Rounds matched, of 1,000 |
|---|---|
| the best net earnings, a tie going to the smaller investment | 900 |
| the best net earnings, a tie going to the larger investment | 1,000 |
| the smallest investment that reaches the most tokens from water | 1,000 |

The second and third readings coincide on every level the probe met; the model uses the second. (The 100 differing rounds are all at level 36, where investing 10 earns what investing 0 earns.)

## Conditional cooperation: a player at E among four deterministic players

`python compare/try_lineups.py compare/variants/current.py 300` (and `... 300 limited`) plays, in each
program, a conditional-cooperation player at E among four selfish or four cooperative players, 300 games,
and prints the distance between E's investment, the canal's level and E's tokens, round by round (the mean
absolute difference, summed over the three series). With the rules the model has (the communication update
after the investment decision; the extraction update on water, 0 when the others took none), full treatment:

| Others | Distance |
|---|---|
| four cooperative | 0.47 |
| four selfish | 0.07 |

Before those two choices the four-selfish line-up's distance was 17.2 (E invested every round as a
cooperator; the other program's E stopped after round 1). Under `limited` treatment the same probe gives 8.4
for four cooperative players, and the readings tried (neighbor-only means, a zero rule for the ratios) did
not bring it down without breaking `full`: that treatment is not matched (`results.md`).

## The selfish player's estimate of the water upstream players leave it

`selfish_rule_probe.py` only put the selfish player at the head. With one selfish player at position 2 among
random players (600 games, 9 rounds a game), the canal levels that came up were compared with the
investments of the two programs, level by level: at levels 46, 47 and 48 the other program invested 10, 9
and 8 (to reach 56) and this model 0. At level 56 the delivery is 15 units a second; the upstream player
takes 15 a second until it has 500 (33.3 seconds), so the second player is left 16 whole seconds of 15, and
the 10 units the upstream player does not need in its last second. With those 10 it has 250 units, the
first amount that earns 10 tokens, and then investing 10 ties with investing nothing, and ties go to the
larger. The estimate therefore caps each upstream player's take at the 500 it wants (the real water step
does not; it was already exact). After that change no level differs at position 2, 3 or 4 either.

Run: `python compare/selfish_rule_probe.py` shows the head; the per-level table of any position is in
`compare/selfish_levels.py`.

## Social values: a player at E among four selfish players (full treatment)

`python compare/sv_probe.py 300 full selfish` (and `cooperative`) plays a social-values player at E among
four deterministic players in each program, and `compare/sv_paths.py` prints E's path game by game. What
the other program does, and what changing its documented settings (`mu`, `alpha`, `beta`, `umin`, `psat`)
shows:

- Round 1: a fraction `psat` of the players (20 to 23 percent) invest 0, all the others invest exactly 5,
  whatever `mu`, `alpha`, `beta` and `umin` are. So the first investment is not the logit choice: a player
  that starts satisfied keeps its last investment (0), and one that does not invests half its endowment.
- A player keeps its investment while its utility (its earnings, less alpha times what it is ahead of the
  others' mean, plus beta times what it is behind) is at least `umin` (with `umin` 0 nobody ever changes;
  with 40, everyone changes from round 2).
- Otherwise it chooses by the logit over investments **1 to 10**: with `mu` 0.01 the choice is uniform over
  those ten, with `mu` 50 it is always 1, and 0 is never chosen after round 1.

This model does the same. The remaining difference is reported in `results.md`.

Social values, the water target (same probes, with line-ups of a social-values player at the head
or at position 3 among four selfish or four cooperative players): the first round 20 to 23 percent of the
players take no water at all and the rest take 300 to 349 units (15 tokens); later, the players that
re-decide take **either 0 or 300**, never an amount between, and a player that took 300 keeps it. So the
targets of the logit are 0 and 300, and the first round's 300 is the same default as the first round's 5.
A logit over the utilities in tokens was far too sharp (the other program's investments are nearly flat over
1 to 10 at `mu` 0.72, and with `mu` 5 the ratio of the probabilities of 1 and 2 is about 2.8, a utility step
of about 0.2 a token invested): the utilities in the logit are divided by 10 here. Result, 1,000 games each
(`results.md`): `full` 49 cells above 3 (worst z 16.4) from 101 (76.7); `limited` 101, unmatched. What is
still different: under `full` the players that re-decide pick 300 with probability about a third in the first
round they do so and about 60 percent later in the other program, and about 45 and 60 percent here.

## Conditional cooperation under `limited`

`python compare/try_lineups.py compare/variants/cc-limited.py 300 limited`: with four selfish players the two
programs give the same numbers (distance 0.04). With four cooperative players the other program's player
invests about 0 in rounds 1 and 2 and starts at round 3 (6.8 on average, then alternating 4.7 and 6.7), and
this model's starts at round 2 (8.0, then alternating 4.0 and 8.1); the distance is 8.4. Taking the update's
ratios over the visible players only (the second variant) changes nothing (8.38). Unresolved.

## Conditional cooperation under `limited`, more probes

Changing the other program's documented settings with a conditional-cooperation player at E among four
cooperative players (`limited`, 100 games each, E's mean investment, rounds 1 to 6):

| Setting | E's investment |
|---|---|
| as run (`comlimscore` 0.17) | 0.1, 0.1, 6.6, 5.1, 6.9, 4.7 |
| `comlimscore` 1 | 0.1, 7.8, 4.0, 7.9, 4.5, 7.8 (the pattern this model shows with 0.17, from round 2) |
| `comlimscore` 0 | 0.1, 0.1, 6.6, 1.9, 6.2, 2.9 |
| `lambda` (communication) 0 | 0.1, 0.1, 7.8, 4.7, 7.8, 4.4 |
| `lambda` 1 | never cooperates |
| `lambda-ext` 0, or both lambdas 0 | never cooperates |
| `lambda-inv` 0 | 0.1, 0.1, 8.0, 4.5, 7.8, 4.3 (as with the setting on) |
| `mean-expC` 0 or 0.9 | as run |

So under `limited` the other program's player is moved by the extraction ratio and the communication, not by
investments (`lambda-inv` changes nothing), and its first round of communication does not lift it as high
as this model's. Other line-ups (the first four are three of one type, a fourth player D beside E, `limited`):
with D selfish and the others cooperative, E never cooperates in the other program and does from round 2 in
this model; with D random, the two are close (4.5 against 4.4 in round 2) and E's round-2 investment falls
with D's round-1 water in both. Reading the ratios over the visible players only (D) lowers none of these
distances (8.34 for four cooperative players); setting the investment ratio to 0 when the others invested
nothing brings the `limited` line-up to 5.5 but breaks `full` (0.43 to 3.5), so it is not adopted. On
the 1,000-game table the visible-players reading gave 108 cells above 3 (106 with the rules as written) and was not kept.

One more difference seen on the way, not a conditional-cooperation one: the other program's cooperative
player invests more than 10 tokens (17 in a game with three selfish players upstream and the canal near 0).
This model caps every investment at the endowment of 10, as the paper's rule does.

## The paper's order of the updates, and its form of the social-values choice

Section 4.5 of the paper puts the communication update before the investment decision, equation 3 right
after the investments, and equation 2 after the water (`compare/variants/cc-paper-order.py`). Against the
other program, 300 games a line-up: `limited`, four cooperative players, distance 8.25 (E never cooperates;
the other program's E cooperates from round 3); `full`, four selfish players, distance 17.2 (E invests every
round); four cooperative players 0.47. The order the model uses (communication after the decision) gives
0.43 and 0.03 under `full`. A conditional-cooperation extraction ratio in crops (tokens) instead of water
units changes nothing under either treatment (8.35 and 0.41).

Equation 5 of the paper (a logit over all 11 investments with weight tau times the utility), against the
fitted form (investments 1 to 10, utilities divided by 10): `sv` against the other program, 400 games,
cells above 3: `full` 56 against 23, `limited` 82 against 85. Kept: the fitted form. No single constant-pull
formula was found that fits every `limited` row; a pull that depends on the neighbor is the open possibility.
