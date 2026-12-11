# Corded Ware households, graves and patrilines

An agent-based model of Corded Ware herders in a Bohemian river basin, 2900 to 2300 BCE, that asks how the father-to-son lines narrowed and whether the graves could tell us.

Version v1.0.0 · GPL v3 or later · Thomas Tuoti

![The basin at 2475 BCE under each mechanism (takeover, out-migration, drift), seed 1, every other setting at its default. Orange, yellow, and pink houses are early lines; blue is R1a-M417. Rendered by NetLogo 7.0.4.](info/three-endings.png)

<sup>*The basin at 2475 BCE under each mechanism (`narrowing-mechanism` `takeover`, `out-migration`, `drift`), `seed` 1, every other setting at its default. Rendered by NetLogo 7.0.4.*</sup>

![Three schematic Corded Ware burials seen from above: an adult woman, an adult man, and a young girl.](info/burials-schematic.png)

<sup>*Three schematic burials seen from above. The body positions follow the sources; the finds are typical examples and their places are not from any real grave. An illustration made for this model with Gemini (Google), generated 26 November 2026.*</sup>

![R1a-M417's share of men at 2475 BCE (left) and adult grave wealth by phase (right), 20 runs of each mechanism.](info/claims-chart.png)

<sup>*20 runs of each mechanism at the default settings, `seed` 1 to 20. Drawn with matplotlib from the claim runs (NetLogo 7.0.4).*</sup>

<sup>*A [takeover run](info/takeover.gif) (`seed` 1, a frame every ten years, 2900 to 2300 BCE, rendered by NetLogo 7.0.4) is also in the `info/` folder; it is a 4 MB GIF.*</sup>

## What it is

Herders of the Corded Ware culture settle a river basin in Bohemia (today's western Czechia) about 2900 BCE, and the model follows them for six centuries. Each household is a family line passed from father to son. Wives marry in from other households. Families feast at funerals, trade for exotic goods, compete for standing, and bury their dead with goods.

Two things changed in the real Bohemian Corded Ware. Graves grew richer and more unequal (Nørtoft and Rohrlach 2026, who scored more than 300 Czech graves), and the father-to-son lines narrowed: five Y-chromosome lineages among early men, almost only R1a-M417 among late ones (Papac et al. 2021).

The model asks how the second could happen, and whether the first, the graves, could tell us. It runs three mechanisms side by side (takeover, out-migration, drift), scores every simulated grave the way the paper scores real ones, and shows which differences the graves and the DNA can and can't see. The basin is invented, not real ground.

It is built on Nørtoft, M. and Rohrlach, A.B. (2026). Cooperation and Competition: Changes in Wealth, Power, and Patrilines in the Czech Corded Ware Culture. *Journal of Neolithic Archaeology* 28: 215-263. [doi:10.12766/jna.2026.7](https://doi.org/10.12766/jna.2026.7)

## What it found

Each statement comes from 20 seeded runs of each mechanism at the default settings (Info tab, "What was found" and "What the model can't tell you").

- Under `takeover`, R1a-M417 holds at least 90 % of the men by 2475 BCE in 13 runs of 20; under `out-migration`, in all 20.

- Under `drift` it never reached 90 % (median 19 %).

- Under `out-migration` the early lines' graves thin out before R1a-M417 arrives (from about 80 men's graves per 25 years to about 28); under `takeover` and `drift` they keep growing until the newcomers come.

- Mean adult grave wealth rises from early to middle to late in 17 to 20 runs of 20, as in the paper.

- Richer R1a-M417 graves don't prove a takeover: the middle phase's R1a-M417 men's graves were clearly richer in 15 out-migration runs of 20, but in only 7 takeover runs.

## Run it

You need [NetLogo](https://ccl.northwestern.edu/netlogo/) 7.0.4 (free) or the [Logos app](https://github.com/well-noted/Logos). Open `corded-ware.nlogox`, press `setup`, then `go`. The run stops at 2300 BCE. The Info tab inside the model file has the full guide.

Settings to try first:

- `narrowing-mechanism`: run `takeover`, then `out-migration`, with the same `seed`. Can you tell them apart from the wealth plot?

- `max-households`: run `drift`, then set it small (15) and run it again.

- `inheritance-share`: set it to 0, then 1, and look at the children's graves.

- `sample-like-paper?`: the wealth plot then uses only as many graves as the paper had.

The model reads its tables from the `data/` folder next to the model file.

## Analysis notebook

`analysis/corded-ware-analysis.ipynb` recomputes the numbers in the Info from the shipped claim runs. It opens in Jupyter or in the Notebooks tab of the [Logos app](https://github.com/well-noted/Logos). Its data are in `analysis/data/`, and each file has a `.dictionary.toml` that gives its source and license.

## Data and credits

| File | Source | License |
|---|---|---|
| `data/nr2026-*.csv` | Values read or digitized from Nørtoft and Rohrlach (2026) | CC BY 4.0 |
| `data/papac2021-y-summary.csv` | Counts stated in Papac et al. (2021) | CC BY-NC 4.0 |
| `data/papac2021-y-lineages.csv` | Nørtoft and Rohrlach Zenodo deposit, [doi:10.5281/zenodo.23882268](https://doi.org/10.5281/zenodo.23882268); the data originate in Papac et al. (2021) | CC BY 4.0 |
| `data/grave-good-types.csv` | Part of the model | see its dictionary |
| `data/qw-fixture-*.csv` | A made-up test table | CC0 1.0 |
| `analysis/data/claim-runs.csv` | The model's own claim runs, seeds 1 to 20 | GPL v3 or later |

Third-party data keep their own licenses. The other sources are:

- Papac, L. et al. (2021). Dynamic changes in genomic and social structures in third millennium BCE central Europe. *Science Advances* 7: eabi6941. [doi:10.1126/sciadv.abi6941](https://doi.org/10.1126/sciadv.abi6941)

- Nørtoft, M. (2022). A new framework for quantifying prehistoric grave wealth. *Journal of Computer Applications in Archaeology* 5: 123-139. [doi:10.5334/jcaa.86](https://doi.org/10.5334/jcaa.86)

- Olalde, I. et al. (2026). Lasting Lower Rhine-Meuse forager ancestry shaped Bell Beaker expansion. *Nature* 652: 938-946. [doi:10.1038/s41586-026-10111-8](https://doi.org/10.1038/s41586-026-10111-8)

The full list is in the Info and in the References.

## References

### Sources for the model

- Nørtoft, M. and Rohrlach, A.B. (2026). Cooperation and Competition: Changes in Wealth, Power, and Patrilines in the Czech Corded Ware Culture. *Journal of Neolithic Archaeology* 28: 215-263. [doi:10.12766/jna.2026.7](https://doi.org/10.12766/jna.2026.7)
- Papac, L. et al. (2021). Dynamic changes in genomic and social structures in third millennium BCE central Europe. *Science Advances* 7: eabi6941. [doi:10.1126/sciadv.abi6941](https://doi.org/10.1126/sciadv.abi6941)
- Olalde, I. et al. (2026). Lasting Lower Rhine-Meuse forager ancestry shaped Bell Beaker expansion. *Nature* 652: 938-946. [doi:10.1038/s41586-026-10111-8](https://doi.org/10.1038/s41586-026-10111-8)
- Nørtoft, M. (2022). A new framework for quantifying prehistoric grave wealth. *Journal of Computer Applications in Archaeology* 5: 123-139. [doi:10.5334/jcaa.86](https://doi.org/10.5334/jcaa.86)
- Nørtoft, M. (2024). *Ranks to Riches, Bust to Posh: Modelling Wealth and Inequality in the Czech Corded Ware culture.* PhD thesis, Saxo Institute, University of Copenhagen.
- Nørtoft, M. (2025). QuantWealth.eu: an online app for easy quantitative wealth and inequality studies. SocArXiv. [doi:10.31235/osf.io/wzcqy_v1](https://doi.org/10.31235/osf.io/wzcqy_v1)

### Software

- NetLogo 7.0.4. Wilensky, U. (1999). NetLogo. Center for Connected Learning and Computer-Based Modeling, Northwestern University. [https://ccl.northwestern.edu/netlogo/](https://ccl.northwestern.edu/netlogo/)
- Logos modeling software, for renderings: [https://github.com/well-noted/Logos](https://github.com/well-noted/Logos)

## Cite this model

```
Tuoti, T. (2026). Corded Ware Households, Graves and Patrilines (version 1.0.0) [NetLogo model]. GitHub: https://github.com/well-noted/corded-ware-abm.
```

Please also cite the paper the model is built on:

Nørtoft, M. and Rohrlach, A.B. (2026). Cooperation and Competition: Changes in Wealth, Power, and Patrilines in the Czech Corded Ware Culture. *Journal of Neolithic Archaeology* 28: 215-263. [doi:10.12766/jna.2026.7](https://doi.org/10.12766/jna.2026.7)

## License

The model's code, Info tab, notes, pictures, and documentation are free software under the GNU General Public License, version 3 or (at your option) any later version (`LICENSE`). The data keep their own licenses, as in the table above.

## Contact and issues

Questions and problems: [github.com/well-noted/corded-ware-abm/issues](https://github.com/well-noted/corded-ware-abm/issues)
