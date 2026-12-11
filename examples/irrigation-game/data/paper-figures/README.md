# Digitized figures of Janssen and Baggio (2017)

Numbers read from the published figures of

> Janssen, M. A., and Baggio, J. A. (2017). Using agent-based models to compare behavioral theories on experimental data:
> Application for irrigation games. *Journal of Environmental Psychology* 52: 194-203. doi:10.1016/j.jenvp.2016.04.018

and from the figures of its supplementary Appendix (doi:10.1016/j.jenvp.2016.04.003).

- `janssen-baggio-2017-fig*.csv`: the article's Figures 2 to 8, 10 and 11 (the human data of the 44 groups, averaged by treatment, and the
  bar totals of the models).
- `supp-figA*.csv`: the Appendix's Figures A4 to A15 (the models' per-round curves).
- Each CSV has a `.dictionary.toml` beside it: the full citation, the figure and page, every column with its unit, the axis calibration and
  method, the reading error, the license note and the file's SHA-256.

**License and credit.** The values are read from figures in a copyrighted article; the authors hold the data and the group records,
which are not available. They are used here as data, with credit, and no page images are included. Cite Janssen and Baggio (2017) and the
figure number wherever the numbers are shown or used. Do not republish the article, its supplement or their figure images.

**How they were made.** The article's figures are vector graphics in the PDF and the Appendix's are EMF vector pictures; marker and bar
coordinates were read from the drawing records (`compare/digitize_figures.py`, `compare/digitize_supplement.py`), not measured on an image. The
reading error of each file is in its dictionary.
