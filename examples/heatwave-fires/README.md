# Heatwave fires, 1941 and 2021

Fire spread on the real ground of two places in British Columbia, hour by hour, under the weather of two record heatwaves, which you can swap.

Version v1.0.0 | GPL v3 or later | Author: Thomas Tuoti

![The near miss, as a movie of the run](info/near-miss.gif)

<sup>*The near miss as it runs: the 1941 lightning under 2021 weather, `fixed-seed?` on, seed 1, every third hour from the evening of day +1 to day +8. Watch the fires run in the afternoons and stall at night. Rendered by NetLogo 7.0.4.*</sup>

## What it is

In July 1941, thunderstorms after days of heat lit hundreds of fires around Vancouver; then the weather turned cool and wet, and the fires were out within days. In June 2021 an even hotter heatwave broke Canada's temperature record at Lytton. A fire started there on June 30 destroyed the village, and the weather after the heat stayed hot and dry.

This model puts fire on the real ground of both places, 100 m to a patch, and lets it spread hour by hour under each summer's real weather (ERA5). It also lets you swap them: the 1941 lightning under the weather of 2021, and the reverse. It is built on Anderson and Chartrand (2026), "Extreme North American heatwaves in 1941 and 2021 drove widespread but contrasting impacts", *Communications Earth & Environment* 7:856, [doi:10.1038/s43247-026-04055-0](https://doi.org/10.1038/s43247-026-04055-0), and on the Canadian Forest Fire Behavior Prediction System and Fire Weather Index System.

![One start spreading on flat ground in a steady wind](info/ellipse.png)

<sup>*A single start on flat ground: fuel type C-7, FFMC 90, BUI 80, wind 15 km/h blowing east, 100 m patches, 16 directions. Each square is a patch, colored by the hour in which fire reaches it; the blue ellipse is the shape the FBP System predicts after 4 hours. Nothing in it is random, so no seed applies. Drawn with matplotlib.*</sup>

**This is a teaching and research model, not a fire forecast.** It is not for planning or for any decision about real fires.

## What it found

Every claim was fixed in advance and is reported as it came out, pass or fail (Info sections "What the runs gave" and "What is real, and what is a stand-in"):

- **The weather after the heat did decide how much burned, but the other way round from the claim.** On the North Shore, the 1941 lightning (22 starts, 20 seeds) burned a median 5798 ha under 1941 weather and 2356 ha under 2021 weather: a ratio of 0.40, where the claim was at least 5. It is a finding about these weather series and this model, to be checked against the mapped 1941 fires, not a verdict on history.

![The 3D view of the North Shore, burning](info/view-3d-north-shore.png)

<sup>*The 3D view of the same run: North Shore, the 1941 lightning under 2021 weather, `fixed-seed?` on, seed 1, tick 192, tilted. Rendered by Logos modeling software.*</sup>

- **Splices:** 1941 weather up to the hottest day and then 2021 burned 1.080 of the full 2021 area; 2021 then 1941 burned 2.331.

- **Lytton, 2021 (one run, one grid each):** on the 2026 fuel grid the run burned 8887 ha, with only 29 ha inside the mapped perimeter, so that test can't succeed. On the 2014b pre-fire grid it burned 148,504 ha, 1.78 times the mapped 83,607 ha.

- **Initial attack** (`suppression?`, off in every other run): under 2021 weather it caught every fire in 13 of 20 seeds, with a median of 100% of the fires caught, the opposite of the claim made in advance.

The model has no crown fire, spotting or fire-made wind (Info section "Limits").

## Run it

You need [NetLogo](https://ccl.northwestern.edu/netlogo/) 7.0.4 (free) or the [Logos app](https://github.com/well-noted/Logos). Open `heatwave-fires.nlogox`, press `setup`, then `go`; one tick is one hour. It reads its terrain, fuels, and weather from the `data/` folder beside the model file (one subfolder per place, and `data/weather/`). The Info tab is inside the model file.

![The two places after setup](info/place-north-shore-and-lytton.png)

<sup>*North Shore (1941 fires), left, and Lytton (2021 fire), right, after setup: `fixed-seed?` on, seed 1, background fuels, 2026 fuel grid, ignitions none, other settings at their default. Rendered by Logos modeling software.*</sup>

Settings to try first:

- `place`: North Shore (1941 fires), or Lytton (2021 fire).

- `weather`: `1941`, `2021`, or a splice (`1941 then 2021`, `2021 then 1941`).

- `ignitions`: `1941 lightning`, `2021 Lytton start`, or click to light your own.

- `suppression?`: firefighting, with `attack-hours` and `catch-ha`, both assumptions.

The near miss: North Shore, the 1941 lightning, weather `2021`, then the same with `1941`. With `fixed-seed?` on, the same `seed` and settings give the same run.

The `fuel-source` setting can name the Canadian Forest Service's 2014b pre-fire fuel grid, which is internal use only and not distributed with this repository. Without it, the model reads the 2026 grid and `fuel-source-used` says so.

## Analysis notebook

`analysis/heatwave-fires-analysis.ipynb` recomputes the numbers in the Info from the shipped run data. It opens in Jupyter or in the Notebooks tab of the [Logos app](https://github.com/well-noted/Logos). The data are in `analysis/data/`, each file with a `.dictionary.toml`.

## Data and credits

Each data set has a dictionary file in `data/` giving its source and license. Third-party data keep their own licenses.

| Data | Source | License |
|---|---|---|
| Weather | ERA5 hourly time series (Hersbach et al. 2020), Copernicus Climate Change Service | CC BY 4.0; contains modified Copernicus Climate Change Service information |
| Elevation | Copernicus DEM GLO-30, DLR and Airbus | Copernicus DEM license (free, producers credited) |
| Fuels, 2026 grid | Canadian National FBP Fuel Type Layer 2026, Natural Resources Canada | Open Government Licence - Canada |
| Fuels, 2014b grid | Canadian Forest Service, National FBP Fuels grid 2014b | CFS End-User Agreement: internal use only, not in this repository |
| Land cover | ESA WorldCover 2021 | CC BY 4.0 |
| Fires | BC Wildfire Service historical fire perimeters and incident locations | Open Government Licence - British Columbia |
| Stations | Environment and Climate Change Canada | ECCC Data Servers End-use Licence |
| First Nations | Indigenous Services Canada, First Nations Location | Open Government Licence - Canada |

The full list is in the Info and in the References below.

## Indigenous data and the land

Both worlds lie on Indigenous lands, and the model uses data about them. It follows the **CARE Principles for Indigenous Data Governance**: Collective Benefit, Authority to Control, Responsibility, and Ethics (Carroll et al. 2020, *Data Science Journal* 19: 43, [doi:10.5334/dsj-2020-043](https://doi.org/10.5334/dsj-2020-043); Global Indigenous Data Alliance). The First Nations locations are used only to name the communities in the Info. No community-specific or traditional knowledge is used, and nothing in the model speaks for any nation.

### Land acknowledgement

**As an individual living and working out of Mesa, Arizona, I recognize the land of the [Akimel
O'odham](https://www.gilariver.org/) and [Pipatsje](https://www.srpmic-nsn.gov/) people, as well as the ongoing colonization and displacement of Indigenous
people around the world and the theft of their lands.**

**I reject any state authority to claim ownership over these, or any, lands -- and argue that Indigenous sovereignty predates and supersedes any government jurisdiction.**

**I commit myself to actively working toward dismantling the systems of oppression that perpetuate
the colonization of Indigenous lands and the displacement of Indigenous peoples.**

**To support Indigenous self-determination in all forms, I personally advocate, in the US, for the
establishment of constitutionally defined federal autonomy for tribes, ending the government
status of "wardship" by granting reservations representation in both the House and Senate, and
abolishing the Bureau of Indian Affairs.**

The lands this model depicts are those of the [Nlaka’pamux](https://www.nntc.ca/who-we-are) around Lytton, and of the [Sḵwx̱wú7mesh](https://www.squamish.net/) (Squamish), [Tsleil-Waututh](https://twnation.ca/), and [xʷməθkʷəy̓əm](https://www.musqueam.bc.ca/) (Musqueam) on the North Shore and Burrard Inlet.

## References

### Sources for the model

- Anderson, S. and Chartrand, S. M. (2026). Extreme North American heatwaves in 1941 and 2021 drove widespread but contrasting impacts. *Communications Earth & Environment* 7:856. [doi:10.1038/s43247-026-04055-0](https://doi.org/10.1038/s43247-026-04055-0)
- Forestry Canada Fire Danger Group (1992). *Development and Structure of the Canadian Forest Fire Behavior Prediction System.* Information Report ST-X-3.
- Wotton, B. M., Alexander, M. E., and Taylor, S. W. (2009). *Updates and Revisions to the 1992 Canadian Forest Fire Behavior Prediction System.* Information Report GLC-X-10.
- Van Wagner, C. E. (1987). *Development and Structure of the Canadian Forest Fire Weather Index System.* Forestry Technical Report 35.
- Van Wagner, C. E. and Pickett, T. L. (1985). *Equations and FORTRAN Program for the Canadian Forest Fire Weather Index System.* Forestry Technical Report 33.
- Van Wagner, C. E. (1977). *A Method of Computing Fine Fuel Moisture Content Throughout the Diurnal Cycle.* Information Report PS-X-69.
- Hersbach, H. et al. (2020). The ERA5 global reanalysis. *Quarterly Journal of the Royal Meteorological Society* 146: 1999-2049. [doi:10.1002/qj.3803](https://doi.org/10.1002/qj.3803)
- Carroll, S. R. et al. (2020). The CARE Principles for Indigenous Data Governance. *Data Science Journal* 19: 43. [doi:10.5334/dsj-2020-043](https://doi.org/10.5334/dsj-2020-043)

### Software

- NetLogo 7.0.4. Wilensky, U. (1999). NetLogo. Center for Connected Learning and Computer-Based Modeling, Northwestern University. [https://ccl.northwestern.edu/netlogo/](https://ccl.northwestern.edu/netlogo/)
- Logos modeling software, for renderings: [https://github.com/well-noted/Logos](https://github.com/well-noted/Logos)

## Cite this model

```
Tuoti, T. (2026). Heatwave fires, 1941 and 2021 (version 1.0.0) [NetLogo model]. GitHub: https://github.com/well-noted/heatwave-fires-abm.
```

Please also cite the article the model is built on:

Anderson, S. and Chartrand, S. M. (2026). Extreme North American heatwaves in 1941 and 2021 drove widespread but contrasting impacts. *Communications Earth & Environment* 7:856. [doi:10.1038/s43247-026-04055-0](https://doi.org/10.1038/s43247-026-04055-0)

## License

Copyright 2026 Thomas Tuoti. The model (its code, its Info tab, its notes, its pictures, and its documentation) is free software under the GNU General Public License, version 3 or (at your option) any later version; see `LICENSE.md`. The data sets keep their own licenses, listed above.

## Contact and issues

Questions and problems: the [issue tracker](https://github.com/well-noted/heatwave-fires-abm/issues).
