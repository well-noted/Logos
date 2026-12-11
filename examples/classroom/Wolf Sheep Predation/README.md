# Worked example: a classroom assignment on Wolf Sheep Predation

A Logos assignment built on a Models Library model, as `docs/classroom.md` describes.

- `Wolf Sheep Predation.lga`: the assignment a student opens (File > Open model..., then choose
  "Logos assignment (*.lga)"). It has three parts.
  - **Part A** varies `wolf-gain-from-food` over 10, 20, 30 and 40.
  - **Part B** varies `initial-number-wolves` over 10, 50, 100 and 200.
  - **Part C** is an observation part: the student runs the model on the Interface tab and
    takes a snapshot at tick 100 and when the wolves peak, with a question about each.

  Parts A and B run 4 times per value to tick 500 (or until the model stops itself). The other
  sliders and the switch are locked at the model's defaults, and `model-version` is locked at
  "sheep-wolves-grass" (the model opens with "sheep-wolves"): with grass, sheep can starve, so
  the populations cycle instead of the sheep filling the world when the wolves die out. Each run
  records the sheep, the wolves and the grass.
- `Wolf Sheep Predation.nlogox` and `Wolf Sheep Predation.experiments.toml`: what the
  assignment was made from. An instructor opens the model and uses File > Make a Logos
  assignment (*.lga)... to make it again, or changes the presets first.

## Credit

The model is Wilensky, U. (1997). NetLogo Wolf Sheep Predation model.
http://ccl.northwestern.edu/netlogo/models/WolfSheepPredation. Center for Connected Learning and
Computer-Based Modeling, Northwestern University, Evanston, IL. Copyright 1997 Uri Wilensky,
licensed under the Creative Commons Attribution-NonCommercial-ShareAlike 3.0 License
(https://creativecommons.org/licenses/by-nc-sa/3.0/). The file here is the Models Library's,
unchanged; its Info tab has the full notice. The presets and this text are Logos's, offered
under the same license as the model.
