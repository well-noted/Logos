### Why, and what would change it

Written by hand from the profiles (`cargo xtask native-speed --profile`) and from single
constructs timed on both engines; the measurements were taken on one machine.

The native engine interprets the tree its compiler makes; NetLogo 7.0.4 compiles each
procedure to Java bytecode, which the JVM compiles to machine code. The native engine is faster
where a step's time goes to work inside primitives (random numbers, `of` over few agents,
`map` and `reduce`, diffusion, global variables, which NetLogo sets slowly). It is slower where
the time goes to many small steps, and above all to walking agentsets: per member, `with`
takes the native engine about 55 ns against NetLogo's 8, `of` 57 against 17, `ask` 70 to 80
against 29 to 38, `count ... with` 58 against 12.5 (2,601 patches or 1,000 turtles, quiet PC).
That is where the slowest models spend their steps:

- **Conditions and reporters over many agents** (`with`, `of`, `count ... with`, each agent
  testing every other): 4 Block Stalagmites, 4 Block Two Stalagmites, Random Basic, Sample
  Stalagmite, Division, Solid Diffusion, Habitat Preference Behavior, GenDrift P global.
- **`ask` over every patch with small bodies** (cellular automata and grids): Life Simple, CA
  1D Elementary, Altruism, Ant Adaptation, Urban Suite - Pollution.
- **Lists grown one item at a time** (`lput` copies the list): CA Stochastic.
- **Steps of microseconds or spent in an extension**, where the ratio says little:
  Distribution Center Discrete Event Simulator (the `time` extension's schedule), GasLab With
  Sound (the `sound` extension), the HubNet activities run without clients.

Closure compilation alone doesn't change this: a prototype (`LOGOS_NATIVE_CLOSURES=1`) that
compiles control, arithmetic, comparisons, procedure calls, `ask`, `with` and `of` brought single
statements level with NetLogo's compiled code, but the library's median step time only to 0.97
of what it was, because the time is in how agents and values are held and walked, not in
dispatching on the tree. The plan that follows from it is in
the native speed plan.
