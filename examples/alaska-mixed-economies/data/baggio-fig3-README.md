# baggio-fig3.csv: the curves of Fig. 3, for the model's two-line plot

**Source and credit.** Every value is read from **Fig. 3 of Baggio, J. A., BurnSilver, S. B.,
Arenas, A., Magdanz, J. S., Kofinas, G. P., and De Domenico, M. (2016). Multiplex social ecological
network analysis reveals how social changes affect community robustness more than resource
depletion. *Proceedings of the National Academy of Sciences* 113(48): 13708-13713.
doi:10.1073/pnas.1604401113.** The figure is a vector drawing in the article's PDF, so the
vertices of each curve are exact coordinates of the drawing, taken to four decimals (the method is in this project's notes). The numbers are the authors'
published results and are credited to them; this file is the project's reshaping of them into one
table, written by `tools/make_reference_csv.py` from `corpus/multiplex/alaska/fig3.txt` (don't
edit it by hand). It is not the authors' data: the authors' networks are in `alaska/`, under their
own license, and are a different thing.

| Column | Meaning |
| :--- | :--- |
| `community` | Wainwright, Kaktovik or Venetie |
| `unit` | What is removed: `households`, `relations`, `resources` (the figure's word for species), or a category of species, `terrestrial`, `marine` or `riverine` |
| `targeting` | `targeted` (the article's ranking: the most productive households, or the relations and species with the most households taking part, first) or `random` (the figure's curve is the **mean of 100 realizations**) |
| `fraction` | The fraction of the units removed, 0 to 1, the figure's x axis (it counts all households; for species categories, the fraction of that category's species) |
| `value` | The relative interconnectedness left, 0 to 1, the figure's y axis |
| `note` | Empty, or where the project's replication does not reproduce this curve: the model draws the published curve anyway, so the gap is seen |

**What is not here.** The article ran every curve under one rule for what a removal takes (the
model's cascade "none"); there is no published curve under the model's other cascades, so the
model says so. A band around the random curves was not read from the figure; none is in the file.
Fig. 1, Table 1 and the 66% in the text are not curves and are not here.
