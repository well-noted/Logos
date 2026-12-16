# Alaska mixed economies

**Three Alaska communities as the households of each and the flows of food and help between them, and the question of what a community loses if parts of it go.**

Version v1.0.0 · GPL v3 or later · Thomas Tuoti

![The 3D floors view of Wainwright's 66 layers turning once around: a stack of translucent floors, one for each layer and colored by its relation, with the households as the same ring of nodes on every floor and the flows as arcs.](info/floors-rotating.gif)

<sup>*Wainwright, intact: `setup` with `seed` 42, the 3D floors view, the camera turning once around the stack (52 frames). Rendered by Logos modeling software.*</sup>

## What it is

The households in this model belong to three communities in Alaska: [Wainwright](https://icas-nsn.gov/wainright/) and [Kaktovik](https://icas-nsn.gov/kaktovik/), Iñupiat communities on the Arctic coast of the North Slope, and Venetie, a Gwich'in Athabascan community in the interior. The networks come from what the households themselves told a survey in 2009 and 2010, carried out by researchers of the University of Alaska Fairbanks together with the communities.

![Wainwright's households in the view, in three sectors (marine, land and river species) with the households that gave the most near the middle and those that only received on the outer ring, joined by flows colored by species group.](info/view-intact.png)

<sup>*Wainwright, intact: `setup` with `seed` 42, `network-view` "current", `view-layout` "rings by giving", `color-flows-by` "species group", `flow-detail` "main flows". Rendered by NetLogo 7.0.4.*</sup>

Every flow is of one species (beluga, bowhead, caribou, char, ducks, geese, grayling, moose, salmon, seal, sheep, smelt, berries) in one relation (sharing, cooperative harvest, helper share, household share, trading, small feast, contribution of fuel or items, equipment lending, cash sharing). Each species-and-relation pair is a layer of a multiplex network: the same households, one network of links for each layer.

The model asks the question of the article it follows (Baggio et al. 2016): **what does the community lose if parts of it go?** A part is a household, a relation, or a species. The answer is read as the relative interconnectedness: how much of the intact community's interconnection is left, from 1 (all of it) to 0 (none).

![The Wainwright network coming apart as households leave one at a time, the most productive first: removed households turn into red rings and the flows they took into faded red lines.](info/coming-apart.gif)

<sup>*Wainwright under `go`: `seed` 42, households, targeted, cascade "none", `network-view` "current" ("rings by giving", "species group", "main flows"). From the intact community to 40 households removed, one frame per removal. Rendered by NetLogo 7.0.4.*</sup>

**This model is a replication of a published analysis, not a portrait of these communities.** It knows nothing of their histories, their law, their languages, or what sharing means to them. A household that is "removed" here is a thought experiment on a network, not a statement about any real household or community.

## Land acknowledgement

**As an individual living and working out of Mesa, Arizona, I recognize the land of the [Akimel O'odham](https://www.gilariver.org/) and [Pipatsje](https://www.srpmic-nsn.gov/) people, as well as the ongoing colonization and displacement of Indigenous people around the world and the theft of their lands.**

**I reject any state authority to claim ownership over these, or any, lands -- and argue that Indigenous sovereignty predates and supersedes any government jurisdiction.**

**I commit myself to actively working toward dismantling the systems of oppression that perpetuate the colonization of Indigenous lands and the displacement of Indigenous peoples.**

**To support Indigenous self-determination in all forms, I personally advocate, in the US, for the establishment of constitutionally defined federal autonomy for tribes, ending the government status of "wardship" by granting reservations representation in both the House and Senate, and abolishing the Bureau of Indian Affairs.**

## CARE principles and the data

The CARE Principles for Indigenous Data Governance (Carroll et al. 2020) ask that data work serve collective benefit, respect Indigenous authority to control data about their peoples and lands, show responsibility, and follow ethical practice. They guide how this model handles its data.

- **What the data describe.** Flows of food and help among households in Wainwright and Kaktovik (Iñupiat communities) and Venetie (a Gwich'in Athabascan community), as households reported them to a survey in 2009 and 2010. The households appear only as numbers.

- **Where they come from.** The edge files are those of Baggio et al. (2016), from github.com/manlius/Alaska, which come from the survey of Kofinas et al. (2016) carried out with the communities (see the first section above). The curves of the article's Fig. 3 were read from the published figure. I collected no new data from people or sites and added no new locations.

- **What they are used for.** Replicating a published analysis and asking, as a thought experiment on a network, what the community loses if parts of it go. Not for any claim about a real household or community.

- **Collective benefit and responsibility.** The model, its data files, and the results are open, and each file lists its source, so others can check, reuse, or correct them.

- **Authority to control.** This model was not developed with or reviewed by the communities. If a community asks for something to change or be removed, it should be.

- **Ethics.** The land acknowledgement above is my own statement. It is not an endorsement by any nation.

Carroll, S. R., Garba, I., Figueroa-Rodríguez, O. L., Holbrook, J., Lovett, R., Materechera, S., Parsons, M., Raseroka, K., Rodriguez-Lonebear, D., Rowe, R., Sara, R., Walker, J. D., Anderson, J., and Hudson, M. (2020). The CARE Principles for Indigenous Data Governance. *Data Science Journal* 19: 43. doi:10.5334/dsj-2020-043

## What it found

The model follows the article, so its results are mostly about how closely it matches the published curves (Info tab, section "How it follows the article, and where it does not").

![Nine small charts of relative interconnectedness against the fraction removed, for households, relations and species in Wainwright, Kaktovik, and Venetie: the published curve and this model's curve lie on each other.](info/baggio-fig3-curves.png)

<sup>*Baggio et al. (2016), Fig. 3, targeted curves, beside this model's own: the red curves are the values in `data/baggio-fig3.csv` (read from the published figure); the blue are what the model's `run-curve` draws for the same community and unit (`seed` 42, headless). Drawn with matplotlib.*</sup>

- Of the 18 targeted curves of the article's Fig. 3, **13** come out to the four decimals the figure can be read to, over their whole length. **2** (the relation curves of Kaktovik and Venetie) agree to four decimals in their first steps and are within 0.4% and 0.2% after. **3** do not fit: Wainwright's marine and riverine curves and Kaktovik's riverine curve.

- The random curves, means of many runs, agree with the figure within what such a mean allows.

- In all three communities the article's answer is that losing key households and the social relations costs more than losing species. Losing an average household costs little: in the article's own random curves households cost less than species.

- Differences from the article remain, among them its Fig. 1, its Table 1 for cooperative harvest and trading, and the text's 66% for Wainwright's households (the figure's curve gives 55.7%). None of this changes the article's conclusions.

## Run it

You need [NetLogo](https://ccl.northwestern.edu/netlogo/) 7.0.4 (free). Open `alaska-mixed-economies.nlogox`, choose a `community`, press `setup`. The Info tab is inside the model file. NetLogo shows the 2D world and the Info; the 3D floors view of the layers (the pictures above) needs a 3D tab, which NetLogo does not have.

![The 3D floors view of Wainwright's layers: a tall stack of translucent floors, one for each of the model's 66 layers, each floor colored by its relation, with the households as the same ring of nodes on every floor and the flows as arcs between them.](info/floors-view.png)

<sup>*Wainwright, intact: `setup` with `seed` 42, then the 3D view tab (floors grouped marine, land, river, help). Rendered by Logos modeling software.*</sup>

The model reads the authors' edge files from the folder named in `data-folder`, which is `data/alaska/` in this repository.

![A close-up of four floors of the view: Bowhead small feast (brown), household share (purple), cooperative harvest (blue) and contribution (pink), with the flows drawn as arcs between the households on each floor.](info/floors-closeup.png)

<sup>*Four of the 66 floors, the bowhead ones with the most flows, with the floor spacing raised to 16: `seed` 42, intact, Wainwright. Rendered by Logos modeling software.*</sup>

Settings to try first:

- `what-to-remove` (households, relations, species, or one group of species) with `which-first` "targeted" or "random", then press `remove next` to take one part at a time, or `go` to keep taking them.

- Press `run curve` to draw the whole curve for your choice, and compare it with the article's curve and the gap plot beneath it.

- `seed` repeats the random removals; random curves average `curve-runs` runs.

![The model's plots after run curve for Wainwright's households, targeted: its own curve and the published curve nearly on top of each other, the gap plot below, and the flow plot.](info/plots.png)

<sup>*The plots after `run curve` for Wainwright's households, targeted.*</sup>

## Analysis notebook

`analysis/alaska-mixed-economies-analysis.ipynb` recomputes the removal curves and compares them with the article's Fig. 3 from the shipped data. It opens in Jupyter. The data are in `analysis/data/`, each table with a dictionary (`*.dictionary.toml`).

## Data and credits

| File | What it is | Source and license |
|---|---|---|
| `data/alaska/Wainwright.edges`, `Kaktovi.edges` (so spelled in the authors' repository), `Venetie.edges` | The edge files of the three communities | Baggio et al. (2016), github.com/manlius/Alaska, commit `6f3803f855c8d7565076e224c33c69a6fd812067`; GNU General Public License v3, kept with the files; see `data/alaska/NOTICE.md` |
| `data/baggio-fig3.csv` | The curves of the article's Fig. 3, read from the published figure | The article's published results; see `data/baggio-fig3-README.md` |

Sources for the model:

- Baggio, J. A., BurnSilver, S. B., Arenas, A., Magdanz, J. S., Kofinas, G. P., and De Domenico, M. (2016). Multiplex social ecological network analysis reveals how social changes affect community robustness more than resource depletion. *Proceedings of the National Academy of Sciences* 113(48): 13708-13713. [doi:10.1073/pnas.1604401113](https://doi.org/10.1073/pnas.1604401113)

- Kofinas, G. P., BurnSilver, S. B., Magdanz, J. S., Stotts, R., and Okada, M. (2016). Subsistence Sharing and Cooperation Networks: Kaktovik, Wainwright, and Venetie, Alaska. OCS Study BOEM 2015-023, University of Alaska Fairbanks, Agricultural and Forestry Experiment Station Miscellaneous Publication 2015-02.

## Cite this model

```
Tuoti, T. (2026). Alaska Mixed Economies (version 1.0.0) [NetLogo model]. GitHub: https://github.com/well-noted/alaska-mixed-economies-abm.
```

Please also cite the article the model follows (Baggio et al. 2016, above) and, for the data, Baggio et al. and Kofinas et al.

## License

Copyright 2026 Thomas Tuoti. The model's code and the layer keys are free software under the GNU General Public License, version 3 or (at your option) any later version; see `LICENSE.md`. The authors' edge files keep their own license, the GNU General Public License v3.

## Contact and issues

Questions and bug reports: [github.com/well-noted/alaska-mixed-economies-abm/issues](https://github.com/well-noted/alaska-mixed-economies-abm/issues). If a community asks for something to change or be removed, it should be.
