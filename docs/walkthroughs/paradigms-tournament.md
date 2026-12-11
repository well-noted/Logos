# Decision rules and tournaments

*A built-in walkthrough: Help › Walkthroughs › Decision rules and tournaments. About 45 to 60 minutes, with a minute or two of waiting. For researchers and instructors who have done Your first sweep.*

How agents decide is often the least certain part of a model. Logos's behavior library (Model ›
Agent behavior…) writes eight decision rules from the behavioral literature into any model as plain
NetLogo, so a model can swap one rule for another and compare them fairly. This walkthrough gives
the "unknown" players of NetLogo's iterated Prisoner's Dilemma model a rule, swaps it, and holds a
tournament between three rules with a measure of the learner's own, read in the results page and a
notebook.

## What you will be able to do afterwards

- Give a model's agents a decision rule (a *paradigm*), say what its options and payoff are, and
  wire it into setup and go.
- Swap one rule for another with one click.
- Set up and run a tournament that compares rules from the same starting conditions, with a
  measure that answers your question.
- Read the tournament's results and notebook, and say whether one rule did better than another
  or than chance.

## Before you start

- Logos with NetLogo 7 installed (for the Models Library), and Python with pandas and matplotlib
  for the notebook.
- The walkthrough opens *Sample Models/Social Science/Prisoner's Dilemma/Prisoner's Dilemma
  N-Person Iterated* and asks you to save a copy: the Models Library is read-only, and the behavior
  library writes two files beside the model.
- The model's **unknown** strategy is an open slot ("can you do better?" in its code). The
  walkthrough fills it with a rule from the literature instead of a hand-written strategy.

## The steps

Five chapters: Set up (1 to 3), A decision rule (4 to 8), Rules to compare (9 to 11), Play (12 to
14) and Tournament (15 to 20). The card ticks the checks of steps 1, 3, 4, 6 to 8, 10, 13, 15 to 17 and 19
as you go.

1. **Make a copy you can edit.** File › Save Model As…, named `PD rules`, in a folder of your own.
2. **The game and its open slot.** The sliders set how many players use each fixed strategy; the
   payoff table gives 3 and 3, 1 and 1, or 5 and 0 points.
3. **Choose the engine.** The Logos native engine runs the 30 games of the tournament in seconds.
4. **Open Agent behavior.** Model › Agent behavior…, breed `turtles`.
5. **Pick a rule.** Q-learning with one state: a learned value for each option, chosen
   epsilon-greedily.

   ![Agent behavior with Q-learning picked](../media/walkthroughs/pt-05-rule.png)

6. **Options and payoff.** `cooperate` and `defect` with both utilities at 0; the payoff
   `ifelse-value partnered? [ label ] [ 0 ]`, the points won this round.
7. **Apply it.** Logos writes `behavior.nls` (plain NetLogo) beside the model, includes it, and
   adds the rule's variables and sliders.
8. **Wire it into setup and go.** Add to setup, then the payoff row's Add to go, then the
   decision row's, so each player learns from this round before choosing the next move.

   ![The rule wired into setup and go](../media/walkthroughs/pt-08-wired.png)

9. **Choose the rules for a tournament.** Q-learning, Satisficing, and Random utility (with equal
   utilities, a coin flip: the baseline). Rules that copy peers are left out, since only the unknown
   players act on the rule's choice.
10. **Set up the tournament.** 10 replicates per rule, 500 steps per run: 30 runs.
11. **What the tournament is.** A BehaviorSpace experiment that varies a new chooser,
    `turtles-paradigm`, and a `replicate` variable that sets each run's seed: every rule starts from
    the same ten setups.
12. **Let the unknown players use it.** In the Code tab (Ctrl+F, `can you do better`), the five
    `ifelse` lines of `to unknown` become `set defect-now? (action = "defect")`; Apply.
13. **Run it.** `random-seed 1 setup repeat 500 [ go ] show unknown-score / max list 1
    num-unknown-games` in the Command Center: 2.64 points per game for Q-learning.
14. **Swap the rule.** Set the chooser to `satisficing` and run the same line: 2.50.

    ![The rule swapped with the turtles-paradigm chooser](../media/walkthroughs/pt-15-swapped.png)

15. **Open the tournament** from the Experiments panel.
16. **Measure what answers your question.** The rules' own reporters count every turtle; add the
    unknown players' average points per game, `unknown-score / max list 1 num-unknown-games`.
17. **Run the tournament.** Thirty runs, a few seconds.
18. **Read the results.** Q-learning about 2.59 points per game, satisficing 2.52, the coin 2.50,
    each with an SD near 0.05 over ten runs. The standard error of a difference of two means is
    √(SD₁²/10 + SD₂²/10): Q-learning against the coin is about 4 standard errors, against
    satisficing about 3.3; satisficing and the coin (about 1) can't be told apart.

    ![The tournament's results by rule](../media/walkthroughs/pt-19-results.png)

19. **Open the notebook**, switch the *Decision rule tournament* cell to the new measure with
    Change…, and Run all.
20. **Read the notebook.** Each rule's measure over 500 rounds with its spread, the final values,
    and why satisficing's aspiration settles near 0.4 (rounds without a partner pay 0).

    ![The notebook's Decision rule tournament cell](../media/walkthroughs/pt-21-notebook.png)

The finish asks three questions: what a tournament shares between rules (the starting
conditions, not the whole game), why a coin-flipping baseline is there, and why a measure of one's
own was needed.

## Numbers in the text

From this walkthrough's runs on the native engine (the seeds are fixed, so a learner's numbers
should match): payoff per game, mean ± SD over ten runs, Q-learning 2.594 ± 0.059, random utility
2.496 ± 0.051, satisficing 2.518 ± 0.043. Satisficing's mean aspiration goes from 5 to about 0.4.
One game with seed 1 (steps 13 and 14): Q-learning 2.64, satisficing 2.50 (random utility 2.48).
