## What is it?

Three Alaska communities, Wainwright, Kaktovik, and Venetie, as the households of each and the
flows of food and help between them that a survey recorded in 2009 and 2010.

Every flow is of one **species** (beluga, bowhead, caribou, char, ducks, geese, grayling, moose,
salmon, seal, sheep, smelt, berries) in one **relation** (sharing, cooperative harvest, helper
share, household share, trading, small feast, contribution of fuel or items, equipment lending,
cash sharing). Each species-and-relation pair is a **layer** of a **multiplex network**: the same
households, one network of links for each layer. A link goes from the household that gave to the
one that received, and weighs pounds a year (items, scaled by the article's authors, in the contribution
layers).

A 3D tab (which NetLogo does not have) can also draw the layers as a stack of floors: one floor for each
layer (66 floors, grouped marine, land, river, then help), the households standing in the same
place on every floor, and each floor in the color of its relation, as in the legend of the 2D view.
Comment lines in the model's code set the floors up. NetLogo shows the 2D world and this Info;
the floors view needs a 3D tab.

![The 3D floors view of Wainwright's layers: a tall stack of translucent floors, one for each of the model's 66 layers, each floor colored by its relation, with the households as the same ring of nodes on every floor and the flows as arcs between them; some floors are empty because Wainwright has no flows in that layer.](file:info/floors-view.png)

*Wainwright, intact: `setup` with `seed` 42 and the other settings as they come, then the 3D view tab, floors grouped marine, land, river, help (the app labels only the floors it has room for). Rendered by Logos modeling software.*

![The same floors view turning once around the stack, so each floor and its flows are seen from every side.](file:info/floors-rotating.gif)

*The same run, `seed` 42, intact: the camera turns once around the stack (52 frames). Rendered by Logos modeling software.*

![A close-up of four floors of the view: Bowhead small feast (brown), household share (purple), cooperative harvest (blue) and contribution (pink), with the flows drawn as arcs between the households on each floor.](file:info/floors-closeup.png)

*Four of the 66 floors, the bowhead ones with the most flows, set apart with the floor spacing raised to 16: `seed` 42, intact, Wainwright. Rendered by Logos modeling software.*

### The question

The model asks the question of the article it follows (Baggio et al. 2016): **what does the
community lose if parts of it go?** A part is a household, a relation (every kind of sharing, say)
or a species. The answer is read as the **relative interconnectedness**: how much of the intact
community's interconnection is left, from 1 (all of it) to 0 (none).

![Wainwright's households in the view, in three sectors (marine, land and river species) with the households that gave the most near the middle and those that only received on the outer ring, joined by flows colored by species group. Rendered by NetLogo 7.0.4.](file:info/view-intact.png)

*Wainwright, intact: `setup` with `seed` 42, `network-view` "current", `view-layout` "rings by
giving", `color-flows-by` "species group", `flow-detail` "main flows". Rendered by NetLogo 7.0.4.*

## How to use it

### 1. Set up

Choose a `community` and press `setup`. The edge files must be in the folder named in
`data-folder`; the model ships with them in `data/alaska/` (see Data under Credits and references below).

### 2. Take it apart by hand

Choose `what-to-remove` (households, relations, species, or one group of species) and
`which-first`:

- **targeted** takes the most productive households first, or the relations or species with
  the most households taking part;

- **random** takes them in any order, from the model's own random numbers, so `seed` repeats it.

Press `remove next` to take one at a time, or `go` to keep taking them until nothing is left
(press `go` again to pause). Each step of `go` is exactly a press of `remove next`: the same
removal, the same numbers. If you change either chooser, the next step starts a new series from
the community as it is.

![The Wainwright network coming apart as households leave one at a time, the most productive first: removed households turn into red rings and the flows they took into faded red lines. Rendered by NetLogo 7.0.4.](file:info/coming-apart.gif)

*Wainwright under `go`: `seed` 42, households, targeted, cascade "none", `network-view`
"current" ("rings by giving", "species group", "main flows"). From the intact community to 40 households removed, one frame
per removal. Rendered by NetLogo 7.0.4.*

### 3. Whole curves

Press `run curve` to draw the whole curve for your choice in the top plot, from the community as
it is (press `setup` first for the intact one). It works on a private copy: the view and your
removals by hand stay as they were.

- Random curves average `curve-runs` runs, so `seed` repeats them.

- `curve-steps` is the number of steps of a random household curve.

### 4. Look closer

Type a household's number in `household` to read the number of layers it is in, its
participation coefficient (how evenly its links are spread across layers, 0 to 1) and what it
gives. The same box chooses the household in the focus view: press `redraw view` to see its
flows, then set `network-view` to ring for the whole community. Household 29 has no row in
any file: it is in the community with no links, and counts in the totals.

### 5. What a removal takes

`cascade-rule` is what a removal does beyond taking what it names.

- **"none"** is the article's rule: a removal takes only the removed parts.

- **"activity"** counts a household as inactive in a layer where it has no links left.

- **"flow"** is this model's own reading of the article's "iterative losses": a household that has
  lost every source of a species stops passing that species on, down the chain. The article's
  results never use "flow"; it is there to show what a different rule would do.

## Reading the view

The `network-view` chooser has three settings. Start with the first.

### focus (the default)

Only the flows of one household are drawn: the one in the `household` box. Setup picks a
household with a manageable number of flows; type another number and press `redraw view`.

- **The household is in the middle**, drawn large and labeled with its number.

- **The households it gave to are on the right**, the ones it received from on the left, and
  those that did both on a small ring around it. The five that exchanged the most pounds with it
  are labeled with their numbers.

- **An arrow runs from giver to receiver**, with its head at the receiver. The line is thicker
  for more pounds. A flow one way and a flow the other way between the same two households
  curve apart.

- **Every other household is a small gray dot** on the outer ring. There are no other lines.

### ring

All households sit on one circle, in blocks by what they gave most: marine, then land, then
river, then those that gave only help, then those that only received. In each block the biggest
givers come first. A colored band outside the circle shows the blocks.

- **The heaviest flows cross the middle as curved arrows**, as in a chord diagram. The
  `top-n-flows` slider says how many (40 at first).

- **A removed household leaves a gap in the band** and a red ring on the circle. The flows it
  took stay as faded red arrows.

### current

The third setting: one circle for each household, placed by `view-layout`, and one line for
each flow, with no arrowheads. `flow-detail` says which flows are drawn.

- **"rings by giving"** gives each species group a sector, with the households that gave the
  most of it near the middle (on a log scale of the pounds given) and those that gave only help
  or only received on the outer ring.

- **"force (fixed seed)"** pulls households that share with each other together.

### The color key

In every view a circle is a household and a line is a flow, so they never share a color
meaning. A circle's size is the pounds the household gave in the survey year (a number only,
never a name), and it has a dark outline. A line's color is its relation. The legend on the left
of the view says the same.

<table>
<tr><th style="background-color:#d9d9d9;color:#000000">In the view</th><th style="background-color:#d9d9d9;color:#000000">It means</th></tr>
<tr><td style="background-color:#cfe3f3;color:#000000">blue circle</td><td style="background-color:#f4f4f4;color:#000000">a household that gave most marine species (whales, seals, fish of the sea)</td></tr>
<tr><td style="background-color:#ecd9c2;color:#000000">brown circle</td><td style="background-color:#f4f4f4;color:#000000">gave most land species (caribou, moose, birds and so on)</td></tr>
<tr><td style="background-color:#cdebd9;color:#000000">green circle</td><td style="background-color:#f4f4f4;color:#000000">gave most river species (salmon, whitefish, char and so on)</td></tr>
<tr><td style="background-color:#e3d3ec;color:#000000">purple circle</td><td style="background-color:#f4f4f4;color:#000000">gave only help: items, fuel, cash or equipment</td></tr>
<tr><td style="background-color:#e4e4e4;color:#000000">gray circle</td><td style="background-color:#f4f4f4;color:#000000">only received (in the focus view, a small gray dot is any household that has no flow with the household in focus)</td></tr>
<tr><td style="background-color:#fbdcb0;color:#000000">orange line</td><td style="background-color:#f4f4f4;color:#000000">sharing</td></tr>
<tr><td style="background-color:#c9d7ea;color:#000000">dark blue line</td><td style="background-color:#f4f4f4;color:#000000">cooperative harvest</td></tr>
<tr><td style="background-color:#c7e9de;color:#000000">teal line</td><td style="background-color:#f4f4f4;color:#000000">helper</td></tr>
<tr><td style="background-color:#dccdea;color:#000000">violet line</td><td style="background-color:#f4f4f4;color:#000000">household share</td></tr>
<tr><td style="background-color:#ebe5b0;color:#000000">olive line</td><td style="background-color:#f4f4f4;color:#000000">trading</td></tr>
<tr><td style="background-color:#e0d0c2;color:#000000">brown line</td><td style="background-color:#f4f4f4;color:#000000">small feast</td></tr>
<tr><td style="background-color:#f7d5e8;color:#000000">pink line</td><td style="background-color:#f4f4f4;color:#000000">contribution of fuel or items</td></tr>
<tr><td style="background-color:#d6d6d6;color:#000000">dark gray line</td><td style="background-color:#f4f4f4;color:#000000">equipment lending</td></tr>
<tr><td style="background-color:#c2eaf0;color:#000000">cyan line</td><td style="background-color:#f4f4f4;color:#000000">cash sharing</td></tr>
<tr><td style="background-color:#f3c9c9;color:#000000">red ring or red line</td><td style="background-color:#f4f4f4;color:#000000">removed: a household a removal took, or a flow it took (faded red). Red is used for nothing else.</td></tr>
</table>

In "current", `color-flows-by` can color the lines by species group instead; the legend changes
to say so.

### What the top of the view says

The top of the view says what is drawn and what share of the community's pounds the flows shown
carry: for the focus, the household's own flows; for the ring, the `top-n-flows` heaviest; for
"current", the flows that `flow-detail` lets through. Flows of items and help carry no pounds, so
they add nothing to the share. The share is of the intact community, so it stays the same as
households are removed.

### Other view settings

- `show-relation` and `show-species-group` show one kind of flow only, in every view.

- `flow-detail` ("main flows", "all flows" or "top N flows") and `view-layout` apply to
  "current" only. "main flows" draws the heaviest flows that together carry 80% of the pounds.

- Press `redraw view` after changing any of them, or the household.

### What a removal shows

A red ring is a removed household, and the flows it took with it stay behind as faded red lines
or arrows, so you see at once what broke.

**Why the biggest circles are not always the first to go.** A circle's size is the pounds the
household gave. The targeted order is the article's ranking, which also counts the layers a
household is active in (the rows between layers in the edge file), so households active in many
layers go first, even when they gave fewer pounds.

The view is worked out once, from the intact community, and drawn with its own random numbers
(`with-local-randomness`), so it changes no number of the model.

## Your curve beside the article's

The top plot names each line in its legend:

- **this model: targeted** and **this model: random (mean)**, the last curves `run curve` drew;

- **your removals**, the dots of `remove next` and `go`;

- **Baggio et al. 2016**, the curve of the article's Fig. 3 for the `community`, `what-to-remove`
  and `which-first` you chose (values read from the published figure, in `data/baggio-fig3.csv`;
  `data/baggio-fig3-README.md` credits them).

The plot below it, **gap from Baggio**, and the monitors `largest gap` and `gap at the end` show
this model minus the article at each of the article's points, so you see exactly where and by how
much the model departs from the figure. Press `run curve` for the setting to see the gap.

![The model's plots after run curve for Wainwright's households, targeted: its own curve and the published curve of Baggio et al. 2016 nearly on top of each other, the gap plot below, and the flow plot.](file:info/plots.png)

*Wainwright, households, targeted, cascade "none", `seed` 42: the plots after `run curve`, then
30 households removed by `go`. Rendered by Logos modeling software.*

- Where the model does not reproduce a curve (the three listed under "How it follows the article"
  below), the published curve is drawn anyway and the `reference` monitor says so: the gap is the
  point.

- The article ran one rule for what a removal takes, the cascade "none", and published no random
  curve for the groups of species. For those settings the monitor says "no published curve for
  this setting" and the plot has the model's lines only.

- For a random curve the published line is the **mean of 100 realizations**; the gap is taken
  against your mean over `curve-runs` runs, so it also shows the noise of a few runs. No band
  around the published mean was read from the figure.

- The `show-baggio?` switch turns the reference off. It only reads and draws: no random number is
  drawn, so everything else is the same with it on or off.

### The flow still moving

The **flow still moving** plot follows your removals by hand: the pounds of food still moving
between households, the flows still there, and the relative interconnectedness, each as a share
of the intact community. The `pounds moving` monitor gives the pounds a year. Watch how fast the
pounds fall when the most productive households go, compared with random ones.

## What was found

The results are in two places: "Things to notice" gives what the model shows about the three communities, and "How it follows the article, and where it does not" gives how closely its curves match the published ones.


## Things to notice

- **Which community is the most interconnected, and which the least?** The intact networks are
  0.127, 0.086 and 0.050.

- **Who are the key households?** The model ranks households by what they give across all the
  layers together (their out-strength over every row of the edge file, the rows between layers
  included), so a household that gives in many layers ranks high.

- **Targeted:** remove the same fraction of households, relations, and species, the most
  productive households first. Which costs the most? In all three communities the article's
  answer is that losing these key households and the social relations costs more than losing
  species.

- **Random:** now remove households in random order. Losing an average household costs little: in
  the article's own random curves households cost less than species, and relations about the
  same. That contrast is the point: the multiplex measures find the highly connected households
  worth targeting.

- **Nobody adapts.** The curves are one-shot. What would a household do if its main sharing
  partner left?

## Households that decide (an illustration)

The `decision-backend` chooser is the hook where a model of adapting households plugs in.

- With "none" (the default) nothing happens.

- With "rule", press `households decide`: each household still in the community scores five
  options (share, contribute, trade, harvest alone, exit) from what it has given and received and
  how much of its network it has lost, and takes one, picked with the model's own random numbers
  (one for each household, so `seed` repeats the step).

Sharing, contributing, and trading make the household's largest flow of that relation 10% larger;
exiting removes it, as a removal does. The scores are a readable illustration of the hook, not
calibrated to anything and not a result. A language-model backend would give the same thing, a
probability for each option, and the same code would read the network each season.

## What it does not do

The surveyed community is one year of flows, not a dynamic model: it has no stocks and no
seasons, and its decisions are only the illustration above. A removal is a thought experiment,
not a prediction about the real community. The households are real people's, which the authors of the article (Baggio et al. 2016)
anonymized: the model gives them numbers only, and never a name or a place.

## Assumptions

The model follows the article's rules, and where the article leaves a rule open it takes the reading below.

**The rules the article leaves open**

The article does not state these rules. Each one is the reading that reproduces its published curves, chosen by comparing the readings with the figure; none of them has a number that was adjusted to make the curves fit:

- a household counts in every layer where it has a link, in either direction;

- a removal takes only the removed parts;

- households go in order of what they give, counted over every row of the edge file, the rows
  between layers included;

- the fraction on the x axis counts all the households;

- relations and species go in order of the number of households taking part (summed over the
  group's layers).

## How it follows the article, and where it does not

![Nine small charts of relative interconnectedness against the fraction removed, targeted, for households, relations and species in Wainwright, Kaktovik, and Venetie: the published curve of Baggio et al. 2016, Fig. 3 (wide, red) and this model's curve (dashed, blue) lie on each other, with small gaps in the tails of two relation curves. Drawn with matplotlib from a headless run of the model's own run curve and the published curve (data/baggio-fig3.csv).](file:info/baggio-fig3-curves.png)

*Baggio et al. (2016), Fig. 3, targeted curves, beside this model's own: the red curves are the
values in `data/baggio-fig3.csv` (read from the published figure); the blue are what the model's
`run-curve` draws for the same community and unit (`seed` 42, headless). Worst gap at the
figure's own steps: 0.0037 (Kaktovik's relation curve), 0.0015 (Venetie's), 0.0001 or less
elsewhere. Drawn with matplotlib.*

### What fits

Of the 18 targeted curves of the article's Fig. 3 (households, relations, species, and the three
groups of species, in three communities), **13** come out to the four decimals the figure can be
read to, over their whole length, by the same code that runs here.

- **2** (the relation curves of Kaktovik and Venetie) agree to four decimals in their first steps
  and are within 0.4% and 0.2% after.

- **3** do not fit: Wainwright's marine and riverine curves and Kaktovik's riverine curve.

- The random curves, means of many runs, agree with the figure within what such a mean allows.

### What does not fit

The comparison with the article finds these differences: the article's Fig. 1; its
Table 1 for cooperative harvest and trading; the text's 66% for Wainwright's households (the
figure's curve gives 55.7%); the three curves above; and the tails of two relation curves. None of
this changes the article's conclusions. The layer key (which number is which species and
relation) is not in the data: it was worked out from the article's supporting information and
checked three ways.

## CARE principles and the data

The CARE Principles for Indigenous Data Governance (Carroll et al. 2020) ask that data work serve collective benefit, respect Indigenous authority to control data about their peoples and lands, show responsibility, and follow ethical practice. They guide how this model handles its data.

- **What the data describe.** Flows of food and help among households in Wainwright and Kaktovik (Iñupiat communities) and Venetie (a Gwich'in Athabascan community), as households reported them to a survey in 2009 and 2010. The households appear only as numbers.

- **Where they come from.** The edge files are those of Baggio et al. (2016), from github.com/manlius/Alaska, which come from the survey of Kofinas et al. (2016) carried out with the communities (see the first section above). The curves of the article's Fig. 3 were read from the published figure. I collected no new data from people or sites and added no new locations.

- **What they are used for.** Replicating a published analysis and asking, as a thought experiment on a network, what the community loses if parts of it go. Not for any claim about a real household or community.

- **Collective benefit and responsibility.** The model, its data files, and the results are open, and each file lists its source, so others can check, reuse, or correct them.

- **Authority to control.** This model was not developed with or reviewed by the communities. If a community asks for something to change or be removed, it should be.

- **Ethics.** The land acknowledgement above is my own statement. It is not an endorsement by any nation.

Carroll, S. R. et al. (2020). The CARE Principles for Indigenous Data Governance. Data Science Journal, 19(1), 43. doi:10.5334/dsj-2020-043

## How to cite

Tuoti, T. (2026). *Alaska Mixed Economies* (version 1.0.0) [NetLogo model]. GitHub: https://github.com/well-noted/alaska-mixed-economies-abm

## Credits and references

### Sources for the model

Baggio, J. A., BurnSilver, S. B., Arenas, A., Magdanz, J. S., Kofinas, G. P., and De Domenico, M.
(2016). Multiplex social ecological network analysis reveals how social changes affect community
robustness more than resource depletion. *Proceedings of the National Academy of Sciences*
113(48): 13708-13713. doi:10.1073/pnas.1604401113

Kofinas, G. P., BurnSilver, S. B., Magdanz, J. S., Stotts, R., and Okada, M. (2016). Subsistence
Sharing and Cooperation Networks: Kaktovik, Wainwright, and Venetie, Alaska. OCS Study BOEM 2015-023,
University of Alaska Fairbanks, Agricultural and Forestry Experiment Station Miscellaneous
Publication 2015-02.

### Data

The edge files `Wainwright.edges`, `Kaktovi.edges` (so spelled in their repository) and
`Venetie.edges`, by the authors of Baggio et al. (2016), from github.com/manlius/Alaska, commit
`6f3803f855c8d7565076e224c33c69a6fd812067`. License: GNU General Public License v3. Dictionary: `data/alaska/NOTICE.md`.

The curves of the article's Fig. 3, read from the published figure: `data/baggio-fig3.csv`.
Dictionary: `data/baggio-fig3-README.md`. The values are the article's published results.

### Software

NetLogo 7.0.4. Wilensky, U. (1999). NetLogo. Center for Connected Learning and Computer-Based
Modeling, Northwestern University. https://ccl.northwestern.edu/netlogo/

- Logos modeling software, for the pictures marked as rendered by it: https://github.com/well-noted/Logos

## Copyright and license

Copyright 2026 Thomas Tuoti.

The model's code and the layer keys: GNU General Public License, version 3 or (at your option) any
later version. The authors' edge files keep their own license, the GNU General Public License v3
(see Data).
