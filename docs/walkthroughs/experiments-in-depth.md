# Experiments in depth

*A built-in walkthrough: Help › Walkthroughs › Experiments in depth. About 40 minutes, with a minute or two of waiting. For researchers and instructors who have done Your first sweep.*

A sweep answers "what does this one slider do?". Most questions about a model are harder: which of
many parameters matter, how many runs a result needs, whether a run can be repeated, and which
value of a parameter matches something you measured. This walkthrough takes one model, Rabbits
Grass Weeds, from a one-slider sweep to a screening design, a ranked list of parameters, a
calibrated one, and a check of Logos's engine against NetLogo. Every step opens the real panels and
points at the control it talks about, and you do each step for real.

## What you will be able to do afterwards

- Say how many runs a setting needs, from your own results rather than a rule of thumb.
- Choose between a sweep, a Morris screening, a Sobol design, and a Latin hypercube, and say why.
- Find the seed and the record of any one run, and say what makes a run repeatable.
- Rank which parameters matter most in a notebook, calibrate the one that does against a value you
  observed, and check Logos's engine against NetLogo.

## Before you start

- Logos with NetLogo 7 installed (the Models Library and the engine comparison need it) and
  Python for the notebook step.
- The walkthrough opens the library model and asks you to save a copy, because the Models Library
  is read-only (on Windows it is under Program Files, and saving there is refused).

## The steps

Five chapters: Set up (1 to 3), Replicates (4 to 7), Running (8 to 11), Screening (12 to 16) and
Beyond (17 and 18). Steps 2, 3, 4, 5, 8, 15, and 16 have checks the card ticks as you go; step 4's
are the form's four fields.

1. **Make a copy you can edit.** File › Save As…, in a folder of your own, and work in that window.
2. **Choose the engine.** Settings › Running models › Engine: the Logos native engine, then
   Reopen now. Designed experiments run on the native engine, which also runs this model's
   experiments in a second or two.

   ![The engine setting](../media/walkthroughs/eid-03-engine.png)

3. **Start with a sweep.** Experiments › New sweep….
4. **One slider, with replicates.** Vary `number` (the starting number of rabbits) over 50, 150
   and 300, with 5 runs per value, each run stopping at tick 200, recording `count rabbits`. The
   five runs of a value are replicates: the model is random.

   ![The New sweep form, filled in](../media/walkthroughs/eid-05-form.png)

5. **Create it**, which writes a BehaviorSpace experiment into the model.
6. **Replicates, seeds and what is measured.** Logos made the replicates by adding a `random-seed`
   variable (1 to 5). The reporters, the setup and go commands, and the time limit are
   BehaviorSpace's own; the Design and the Logos settings are kept beside the model in an
   `.experiments.toml` file.
7. **Workers.** How many runs go at once. It makes no difference for 15 short runs.
8. **Run it and watch it.** The run's page counts the runs, names the engine that ran them and
   how.
9. **One run's record.** Click a row of the Runs table, then Provenance: the settings, the
   `random-seed`, the worker, the times, and the model, engine, and files used.

   ![One run's record, with its provenance open](../media/walkthroughs/eid-10-record.png)

10. **Read the results.** Mean, SD, and range of `count rabbits` for each starting number, with
    every run drawn. The means (about 227, 216 and 223) differ by less than the runs at one value
    differ among themselves: the starting number hardly mattered.

    ![The sweep's results](../media/walkthroughs/eid-11-results.png)

11. **Ask what to run next.** Logos works out that a setting needs about 4 runs (the learner's 5
    were enough) and offers a Morris (200 runs) or a Sobol (960 runs) experiment. Set up a Morris
    experiment.

    ![The suggestion for the next experiment](../media/walkthroughs/eid-12-next.png)

12. **Make it a screening design.** Remove the `random-seed` row, set Repetitions to 1 and the
    Setup commands to `random-seed 42 setup`. A Morris design runs each parameter set once, with the
    same random numbers.
13. **Choose the parameters.** Design › Morris trajectories, 10 trajectories, and add
    `birth-threshold` and `grass-grow-rate`, each from 5 to 20: 10 × (3 + 1) = 40 runs. The step
    also says when to use a sweep, Morris, Sobol and a Latin hypercube.

    ![The Design section with its ranges](../media/walkthroughs/eid-14-design.png)

14. **Say what to analyze.** Add Sensitivity indices (Sobol or Morris) for `count rabbits`.
15. **Run the design.** Forty runs take a few seconds on the native engine.
16. **Rank the parameters in a notebook.** Open in new notebook, then Run all (the first run
    starts Python and can take a minute). `mu_star` is about 257 for `grass-grow-rate`, against 54
    and 39 for the other two.

    ![The notebook's design check and sensitivity indices](../media/walkthroughs/eid-17-notebook.png)

17. **Calibrate the parameter that matters.** On the first experiment, Calibration › Expected
    improvement, parameter `grass-grow-rate`, observed `count rabbits` 260, Calibrate (about a
    minute). The best match is about 17, with an interval of about 16.8 to 17.4.

    ![A finished calibration](../media/walkthroughs/eid-18-calibration.png)

18. **Compare engines.** The same experiment on both engines at the same seeds: 75 runs on each,
    about a minute and a half, and the report says all 75 are identical bit for bit.

    ![The engine comparison](../media/walkthroughs/eid-19-compare.png)

The closing card (Finish) says where to go next and asks two questions: which design ranks many
parameters cheaply, and what makes a run repeatable.

## What is in the app, and what is not

- Latin hypercube and Sobol are in the Design list. The walkthrough runs only Morris. A Latin
  hypercube of 30 samples over the same three parameters was run once as a check and finished
  (30 runs); Sobol was not run.
- Run replay and run fingerprints are not in the app (the run recording and browser export note
  is a design). What the app keeps is the run record (step 9) and the Design check (step 16). The
  Replay button on a run's page is for models that call a language model.

