"""Build analysis/alaska-mixed-economies-analysis.ipynb (cells only, no outputs).

    python analysis/tools/build_notebook.py
    jupyter nbconvert --to notebook --execute --inplace analysis/alaska-mixed-economies-analysis.ipynb
"""
import pathlib

import nbformat as nbf

here = pathlib.Path(__file__).resolve().parents[1]
cells = []


def md(s):
    cells.append(nbf.v4.new_markdown_cell(s.strip("\n")))


def code(s):
    cells.append(nbf.v4.new_code_cell(s.strip("\n")))


md(r"""
# Alaska mixed economies: removal curves against Baggio et al. (2016), Fig. 3

## What this notebook does

The model asks what three Alaska communities (Wainwright, Kaktovik and Venetie) lose if parts of them go: a household, a social relation or a species. It follows Baggio et al. (2016) and draws the model's curves beside the published ones. This notebook does the same from the shipped data, without the model:

1. it reads the three edge files and the layer keys, and recomputes the **relative interconnectedness** left as parts are removed;
2. it compares the **targeted** curves (most productive households first; relations and species with the most households taking part first) with the curves of Fig. 3, point by point, and shows the **gap**;
3. it shows where the recomputed curves do **not** follow the figure, and what the article's text says against the figure;
4. it compares **targeted with random** removal, and households with relations and species;
5. it checks every number the Info tab states against the values computed here.

A removal here is a thought experiment on a network. It says nothing about any real household or community; the households appear only as numbers.

### The measure

Each household is active in the layers (a species in one relation) where it has a link, in either direction. If $k_i$ is the number of layers household $i$ is active in, $N$ the number of households (nodes) and $L$ the number of layers, the interconnectedness is

$$I = \frac{\sum_i k_i\,(k_i - 1)}{N\,L\,(L - 1)}$$

and the curves show $I / I_0$, with $I_0$ the intact value, against the fraction removed. The article's rules, as the Info tab states them: a removal takes only the removed parts (no other household loses a layer); households go in order of what they give, counted over every row of the edge file, the rows between layers included; relations and species go in order of the number of households taking part, summed over the group's layers; the fraction of households counts all the nodes.
""")

md(r"""
## Data

| File | What it holds | Source and license |
|---|---|---|
| `../data/alaska/Wainwright.edges`, `Kaktovi.edges`, `Venetie.edges` | The three multiplex networks: one row per link, `nodeFrom layerFrom nodeTo layerTo weight` (pounds a year; items, scaled by the authors, in the contribution layers). Read in place from the model's `data/alaska/` folder, byte for byte as the authors published them. | Baggio et al. (2016), github.com/manlius/Alaska, commit `6f3803f`; GNU GPL v3. The survey behind them: Kofinas et al. (2016), carried out with the communities in 2009 and 2010. |
| `data/layer-keys.csv` | What each layer number is: species, category, relation | Worked out from the article's supporting information; GPL-3.0-or-later |
| `data/baggio-fig3.csv` | The curves of Fig. 3, read from the published figure (exact vertices of the vector drawing, four decimals) | Baggio et al. (2016), credited to the authors; the values are the article's published results |

**Care note.** The model and this notebook use data that describe flows of food and help among households in Wainwright and Kaktovik (Iñupiat communities) and Venetie (a Gwich'in Athabascan community), as households reported them to a survey. No new data were collected and no locations were added. The analysis replicates a published method and is not a claim about any real household or community. It was not developed with or reviewed by the communities; if a community asks for something to change or be removed, it should be (the Info tab says the same, with the CARE Principles of Carroll et al. 2020).
""")

code(r"""
import numpy as np
import pandas as pd
import matplotlib.pyplot as plt

plt.rcParams.update({"figure.dpi": 100, "font.size": 8, "axes.spines.top": False, "axes.spines.right": False})

COMMUNITIES = ["Wainwright", "Kaktovik", "Venetie"]
EDGE_FILES = {"Wainwright": "../data/alaska/Wainwright.edges", "Kaktovik": "../data/alaska/Kaktovi.edges",
              "Venetie": "../data/alaska/Venetie.edges"}
N_NODES = {"Wainwright": 218, "Kaktovik": 164, "Venetie": 206}   # the authors' README; node 29 has no row in any file
PUBLISHED = "#c0392b"   # the article's curve (wide, red) as in the Info's picture
RECOMPUTED = "#2166ac"  # the curve recomputed here (dashed, blue)

keys = pd.read_csv("data/layer-keys.csv")
fig3 = pd.read_csv("data/baggio-fig3.csv")

# One list of (what, number in the Info, number computed here, how close counts as equal) for the last section.
checks = []

def check(what, info_value, computed, tol=0.0):
    checks.append((what, info_value, computed, tol))


class Community:
    # One community: the household-by-layer activity table, what each household gives, and the groups of layers.
    def __init__(self, name):
        self.name = name
        e = pd.read_csv(EDGE_FILES[name], sep=r"\s+", header=None, names=["a", "la", "b", "lb", "w"])
        self.rows, self.interlayer_rows = len(e), int((e.la != e.lb).sum())
        self.layers = keys[keys.community == name].sort_values("layer").reset_index(drop=True)
        self.N, self.L = N_NODES[name], len(self.layers)
        intra = e[e.la == e.lb]
        self.active = np.zeros((self.N, self.L), bool)            # household i is active in layer l (a link in either direction)
        self.active[intra.a.to_numpy() - 1, intra.la.to_numpy() - 1] = True
        self.active[intra.b.to_numpy() - 1, intra.la.to_numpy() - 1] = True
        self.gives = np.zeros(self.N)                              # out-strength over every row, interlayer rows included
        np.add.at(self.gives, e.a.to_numpy() - 1, e.w.to_numpy())
        self.has_row = np.zeros(self.N + 1, bool)
        self.has_row[e.a.to_numpy()] = True
        self.has_row[e.b.to_numpy()] = True
        self.Z = self.N * self.L * (self.L - 1)
        k = self.active.sum(1)
        self.I0 = (k * (k - 1)).sum() / self.Z
        self.order = np.lexsort((np.arange(self.N), -self.gives))   # most productive first; ties to the smaller number

    def rel_I(self, kept_nodes, kept_layers):
        k = self.active[:, kept_layers].sum(1) * kept_nodes
        return (k * (k - 1)).sum() / self.Z / self.I0

    def groups(self, unit):
        # the groups of layers for a unit, in the order the targeted curve removes them
        attr = "relation" if unit == "relations" else "resource"
        g = {}
        for i, v in enumerate(self.layers[attr]):
            if isinstance(v, str) and v:
                g.setdefault(v, []).append(i)
        count = {name: int(self.active[:, idx].sum()) for name, idx in g.items()}
        names = sorted(g, key=lambda n: (-count[n], n))
        if unit in ("terrestrial", "marine", "riverine"):
            names = [n for n in names if self.layers.category[g[n][0]] == unit]
        return g, names

    def targeted(self, unit, fractions):
        fractions = np.asarray(fractions)
        out = []
        allL, allN = np.ones(self.L, bool), np.ones(self.N)
        if unit == "households":
            for f in fractions:
                kept = allN.copy(); kept[self.order[:int(round(f * self.N))]] = 0
                out.append(self.rel_I(kept, allL))
        else:
            g, names = self.groups(unit)
            n = len(names) if unit in ("terrestrial", "marine", "riverine") else len(g)
            for f in fractions:
                kept = allL.copy()
                for nm in names[:int(round(f * n))]:
                    kept[g[nm]] = False
                out.append(self.rel_I(allN, kept))
        return np.array(out)

    def random(self, unit, fractions, runs=200, seed=2016):
        # mean and standard deviation over `runs` random orders, at the given fractions
        rng = np.random.default_rng(seed)
        fractions = np.asarray(fractions)
        allL = np.ones(self.L, bool)
        vals = np.zeros((runs, len(fractions)))
        if unit == "households":
            k = self.active.sum(1)
            c = (k * (k - 1)).astype(float)
            m = np.rint(fractions * self.N).astype(int)
            for r in range(runs):
                cum = np.concatenate([[0.0], np.cumsum(c[rng.permutation(self.N)])])
                vals[r] = (c.sum() - cum[m]) / self.Z / self.I0
        else:
            g, names = self.groups(unit)
            n = len(g)
            m = np.rint(fractions * n).astype(int)
            for r in range(runs):
                perm = rng.permutation(list(g))
                steps = []
                kept = allL.copy()
                steps.append(self.rel_I(np.ones(self.N), kept))
                for nm in perm:
                    kept[g[nm]] = False
                    steps.append(self.rel_I(np.ones(self.N), kept))
                vals[r] = np.array(steps)[m]
        return vals.mean(0), vals.std(0, ddof=1)


comm = {c: Community(c) for c in COMMUNITIES}

def published(c, unit, targeting):
    d = fig3[(fig3.community == c) & (fig3.unit == unit) & (fig3.targeting == targeting)].sort_values("fraction")
    return d.fraction.to_numpy(), d.value.to_numpy(), d.note.dropna().iloc[0] if d.note.notna().any() else ""

pd.DataFrame({"nodes": {c: comm[c].N for c in COMMUNITIES}, "layers": {c: comm[c].L for c in COMMUNITIES},
              "rows in the file": {c: comm[c].rows for c in COMMUNITIES},
              "rows between layers": {c: comm[c].interlayer_rows for c in COMMUNITIES},
              "interconnectedness of the intact network": {c: round(comm[c].I0, 4) for c in COMMUNITIES}})
""")

md(r"""
## 1. The intact networks

**Claim.** The intact networks' interconnectedness is 0.127 for Wainwright, 0.086 for Kaktovik and 0.050 for Venetie. Household 29 has no row in any file: it is in the community with no links, and counts in the totals.

The table above gives each community's size and its interconnectedness, computed from the rows of the edge files with the formula above.
""")

code(r"""
for c, v in zip(COMMUNITIES, (0.127, 0.086, 0.050)):
    check(f"{c}: interconnectedness of the intact network", v, comm[c].I0, 0.0005)
no_row = {c: [i for i in range(1, comm[c].N + 1) if not comm[c].has_row[i]] for c in COMMUNITIES}
check("household 29 has no row in any of the three files", True, all(no_row[c] == [29] for c in COMMUNITIES))
no_row
""")

md(r"""
## 2. The targeted curves, point by point against Fig. 3

**Claim.** Of the 18 targeted curves of Fig. 3 (households, relations, species and the three groups of species, in three communities), 13 come out to the four decimals the figure can be read to over their whole length; 2 (the relation curves of Kaktovik and Venetie) agree in their first steps and are within 0.4 % and 0.2 % after; 3 do not fit (Wainwright's marine and riverine curves and Kaktovik's riverine curve). The worst gap at the figure's own steps is 0.0037 (Kaktovik's relation curve) and 0.0015 (Venetie's), and 0.0001 or less elsewhere.

The gap is this notebook's curve minus the article's, at each of the figure's own points.
""")

code(r"""
UNITS = ["households", "relations", "resources", "terrestrial", "marine", "riverine"]
UNIT_NAME = {"households": "households", "relations": "relations", "resources": "species",
             "terrestrial": "terrestrial species", "marine": "marine species", "riverine": "riverine species"}
rows, curves = [], {}
for c in COMMUNITIES:
    for u in UNITS:
        f, v, note = published(c, u, "targeted")
        mine = comm[c].targeted(u, f)
        curves[(c, u)] = (f, v, mine)
        rows.append({"community": c, "curve": UNIT_NAME[u], "points": len(f), "largest gap": float(np.abs(mine - v).max()),
                     "note": note})
gap_table = pd.DataFrame(rows)
gap_table["follows the figure"] = np.where(gap_table["largest gap"] <= 0.00015, "to four decimals",
                                  np.where(gap_table["note"].str.contains("half a percent"), "first steps exact, tail within 0.4 %", "no"))
n_exact = int((gap_table["follows the figure"] == "to four decimals").sum())
n_tail = int((gap_table["follows the figure"].str.startswith("first steps")).sum())
n_no = int((gap_table["follows the figure"] == "no").sum())
check("targeted curves that follow Fig. 3 to four decimals, of 18", 13, n_exact)
check("relation curves that agree in the first steps and differ by under 0.4 % after", 2, n_tail)
check("targeted curves that do not fit", 3, n_no)
g = gap_table.set_index(["community", "curve"])["largest gap"]
check("largest gap, Kaktovik's relation curve", 0.0037, g[("Kaktovik", "relations")], 0.00006)
check("largest gap, Venetie's relation curve", 0.0015, g[("Venetie", "relations")], 0.00006)
elsewhere = gap_table[gap_table["follows the figure"] == "to four decimals"]["largest gap"].max()
check("largest gap on the other fitting curves is 0.0001 or less", True, bool(elsewhere <= 0.00015))
show = gap_table.copy()
show["largest gap"] = show["largest gap"].map(lambda x: f"{x:.4f}")
show[["community", "curve", "points", "largest gap", "follows the figure"]]
""")

md(r"""
The three curves that "do not fit" are the three of the Info: the table lists them with a gap far above the four decimals. Everything else follows the figure.

### Households, relations and species

The 9 curves below are the targeted curves for households, relations and species. The article's curve is the wide red line, the recomputed curve the dashed blue one; they lie on each other.
""")

code(r"""
fig, axs = plt.subplots(3, 3, figsize=(7, 6.0), sharey=True)
for j, c in enumerate(COMMUNITIES):
    for i, u in enumerate(["households", "relations", "resources"]):
        f, v, mine = curves[(c, u)]
        ax = axs[i, j]
        ax.plot(f, v, color=PUBLISHED, lw=4, alpha=0.8, label="Baggio et al. 2016, Fig. 3")
        ax.plot(f, mine, color=RECOMPUTED, lw=1.5, ls="--", label="recomputed here")
        if i == 0: ax.set_title(c, fontsize=9)
        if j == 0: ax.set_ylabel(f"{UNIT_NAME[u]}\nrelative interconnectedness")
        if i == 2: ax.set_xlabel("fraction removed")
axs[0, 0].legend(frameon=False, fontsize=7, loc="upper right")
fig.tight_layout()
""")

md(r"""
### The gap, curve by curve

The bars show the largest gap of each targeted curve (note the logarithmic axis). Bars at or below 0.00015 are curves that follow the figure to four decimals; the rest are listed in the next section.
""")

code(r"""
fig, ax = plt.subplots(figsize=(7, 3.6))
labels = [f"{r.community[:4]}. {r.curve}" for r in gap_table.itertuples()]
vals = np.maximum(gap_table["largest gap"].to_numpy(), 1e-5)
colors = [RECOMPUTED if v <= 0.00015 else (PUBLISHED if v > 0.01 else "#e08a2b") for v in gap_table["largest gap"]]
ax.bar(range(len(vals)), vals, color=colors)
ax.axhline(0.00015, color="#888888", ls="--", lw=1)
ax.set_yscale("log"); ax.set_ylim(1e-5, 1)
ax.set_xticks(range(len(vals))); ax.set_xticklabels(labels, rotation=75, ha="right", fontsize=6.5)
ax.set_ylabel("largest gap (log scale)")
ax.text(len(vals) - 0.5, 0.00019, "0.00015: four decimals", ha="right", color="#555555")
fig.tight_layout()
""")

md(r"""
## 3. Where the recomputed curves do not follow the article

**Claim.** The comparison finds differences in three curves (Wainwright's marine and riverine curves and Kaktovik's riverine curve), in the tails of two relation curves, and in the text's 66 % for Wainwright's households, where the figure's curve gives 55.7 %.

### The three curves of species groups

Each plot shows one group of species removed in order of the households taking part. The article's riverine curves for Wainwright and Kaktovik are level at the value one beluga layer leaves, and Wainwright's marine curve starts lower than the recomputed one; the files do not give these curves. The other six agree.
""")

code(r"""
fig, axs = plt.subplots(3, 3, figsize=(7, 6.0), sharey=True)
for j, c in enumerate(COMMUNITIES):
    for i, u in enumerate(["terrestrial", "marine", "riverine"]):
        f, v, mine = curves[(c, u)]
        ax = axs[i, j]
        ax.plot(f, v, color=PUBLISHED, lw=4, alpha=0.8, label="Baggio et al. 2016, Fig. 3")
        ax.plot(f, mine, color=RECOMPUTED, lw=1.5, ls="--", marker="o", ms=3, label="recomputed here")
        if i == 0: ax.set_title(c, fontsize=9)
        if j == 0: ax.set_ylabel(f"{UNIT_NAME[u]}\nrelative interconnectedness")
        if i == 2: ax.set_xlabel("fraction of group removed")
        if gap_table[(gap_table.community == c) & (gap_table.curve == UNIT_NAME[u])]["follows the figure"].iloc[0] == "no":
            ax.set_facecolor("#fbeeee")
axs[0, 0].legend(frameon=False, fontsize=7, loc="upper right")
fig.tight_layout()
gap_table[gap_table["follows the figure"] == "no"][["community", "curve", "largest gap", "note"]].round(3)
""")

md(r"""
The shaded panels are the three that do not fit. Their notes (last column of the table) say which removal the figure's curve corresponds to instead.

### What a fifth of the households costs, and the text's 66 %

The article's text and the figure differ for Wainwright. In the figure "20 % of the households" is 20 % of all nodes (44, 33 and 41 nodes).
""")

code(r"""
text_value = {"Wainwright": 66, "Kaktovik": 80, "Venetie": 80}   # the article's text, as the replication note quotes it
rows = []
for c in COMMUNITIES:
    f20 = round(0.2 * comm[c].N) / comm[c].N       # a fifth of the nodes, to a whole number of nodes
    cut = 100 * (1 - comm[c].targeted("households", [f20])[0])
    f, v, _ = published(c, "households", "targeted")
    fig_cut = 100 * (1 - np.interp(f20, f, v))
    rows.append({"community": c, "nodes removed": int(round(0.2 * comm[c].N)), "reduction, recomputed (%)": round(cut, 1),
                 "reduction, Fig. 3 (%)": round(fig_cut, 1), "article's text (%)": text_value[c]})
fifth = pd.DataFrame(rows).set_index("community")
check("Wainwright: reduction with a fifth of the nodes removed, from the figure's curve, percent", 55.7, fifth.loc["Wainwright", "reduction, Fig. 3 (%)"], 0.1)
check("Wainwright: the same, recomputed here, percent", 55.7, fifth.loc["Wainwright", "reduction, recomputed (%)"], 0.1)
fifth
""")

md(r"""
The recomputed reductions are 55.7, 79.1 and 81.0 %. The text's 80 % for Kaktovik and Venetie agree with the figure; Wainwright's 66 % is the outlier in the text, not in the figure. (The text's values are as the replication note quotes them; they are not in a shipped data file.)
""")

md(r"""
## 4. Households and relations cost more than species

**Claim.** In all three communities the article's answer is that losing the key households and the social relations costs more than losing species, when the same fraction is removed, most productive first. In the article's random curves, households cost less than species, and relations about the same.

The curves for households, relations and species have different steps, so each is read at the same fractions by straight lines between its points. The first picture shows the targeted curves (as published) and the random ones, the second the difference species minus the others.
""")

code(r"""
GRID = np.linspace(0.05, 0.95, 19)
def at_grid(c, u, t):
    f, v, _ = published(c, u, t)
    return np.interp(GRID, f, v)

fig, axs = plt.subplots(2, 3, figsize=(7, 4.6), sharey=True)
STYLE = {"households": ("#7b3294", "households"), "relations": ("#1b9e77", "relations"), "resources": ("#a6761d", "species")}
verdict = {}
for j, c in enumerate(COMMUNITIES):
    for i, t in enumerate(["targeted", "random"]):
        ax = axs[i, j]
        cur = {u: at_grid(c, u, t) for u in STYLE}
        for u, (col, lab) in STYLE.items():
            ax.plot(GRID, cur[u], color=col, lw=2, label=lab)
        verdict[(c, t)] = cur
        if i == 0: ax.set_title(c, fontsize=9)
        if j == 0: ax.set_ylabel(f"{t}\nrelative interconnectedness")
        if i == 1: ax.set_xlabel("fraction removed")
axs[0, 0].legend(frameon=False, fontsize=7)
fig.tight_layout()

rows = []
for c in COMMUNITIES:
    tt, rr = verdict[(c, "targeted")], verdict[(c, "random")]
    rows.append({"community": c,
                 "targeted: households below species at every fraction": bool((tt["households"] < tt["resources"]).all()),
                 "targeted: relations below species at every fraction": bool((tt["relations"] < tt["resources"]).all()),
                 "random: households above species at every fraction": bool((rr["households"] > rr["resources"]).all()),
                 "random: largest gap between relations and species": round(float(np.abs(rr["relations"] - rr["resources"]).max()), 3)})
ordering = pd.DataFrame(rows).set_index("community")
check("targeted: households cost more than species, in all three communities", True, bool(ordering.iloc[:, 0].all()))
check("targeted: relations cost more than species, in all three communities", True, bool(ordering.iloc[:, 1].all()))
check("random: households cost less than species, in all three communities", True, bool(ordering.iloc[:, 2].all()))
check("random: relations and species about the same (within 0.05), in all three communities", True, bool((ordering.iloc[:, 3] <= 0.05).all()))
ordering
""")

md(r"""
All four statements hold at every fraction from 0.05 to 0.95 in all three communities. Targeted loss of households and relations falls well below the species curve; random loss of households sits above it; random relations and species lie almost on one another. The multiplex measures find the highly connected households worth targeting.
""")

md(r"""
## 5. Random curves against the published means

**Claim.** The random curves, means of many runs, agree with the figure within what such a mean allows. The published line is the mean of 100 realizations.

The recomputed random curve is the mean of 200 random orders (seed 2016). The gap is allowed to be 0.03 plus two standard errors of a mean of 100 runs (the standard deviation of the 200 runs divided by 10).
""")

code(r"""
rows, rcurves = [], {}
for c in COMMUNITIES:
    for u in ["households", "relations", "resources"]:
        f, v, _ = published(c, u, "random")
        mean, sd = comm[c].random(u, f, runs=200, seed=2016)
        allowed = 0.03 + 2 * sd / np.sqrt(100)
        rcurves[(c, u)] = (f, v, mean, sd)
        rows.append({"community": c, "curve": UNIT_NAME[u], "points": len(f), "largest gap": float(np.abs(mean - v).max()),
                     "allowed at that point": float(allowed[np.abs(mean - v).argmax()]),
                     "within what a mean allows": bool((np.abs(mean - v) <= allowed).all())})
rand_table = pd.DataFrame(rows)
check("random curves that agree with the published mean within what a mean of 100 runs allows, of 9", 9, int(rand_table["within what a mean allows"].sum()))

fig, axs = plt.subplots(3, 3, figsize=(7, 6.0), sharey=True)
for j, c in enumerate(COMMUNITIES):
    for i, u in enumerate(["households", "relations", "resources"]):
        f, v, mean, sd = rcurves[(c, u)]
        ax = axs[i, j]
        ax.fill_between(f, mean - 2 * sd, mean + 2 * sd, color=RECOMPUTED, alpha=0.12, lw=0)
        ax.plot(f, v, color=PUBLISHED, lw=4, alpha=0.8, label="Baggio et al. 2016, Fig. 3 (mean of 100)")
        ax.plot(f, mean, color=RECOMPUTED, lw=1.5, ls="--", label="recomputed here (mean of 200)")
        if i == 0: ax.set_title(c, fontsize=9)
        if j == 0: ax.set_ylabel(f"random {UNIT_NAME[u]}\nrelative interconnectedness")
        if i == 2: ax.set_xlabel("fraction removed")
axs[0, 0].legend(frameon=False, fontsize=6.5, loc="upper right")
fig.tight_layout()
rand_table.round(4)
""")

md(r"""
The shaded band is two standard deviations of a single random run, so it shows how much one run wanders, not how far a mean of 100 may sit from the published one. The published mean lies inside the allowed distance everywhere, as the table says.
""")

md(r"""
## Check against the Info

Each line compares a number or statement in the Info tab with the value computed above. A value written with "about" counts as equal within the stated rounding.
""")

code(r"""
rows = []
for what, info_value, computed, tol in checks:
    if isinstance(info_value, bool):
        ok = bool(computed) == info_value
    else:
        ok = abs(float(computed) - float(info_value)) <= tol + 1e-9
    shown = computed if isinstance(computed, (bool, int, np.integer)) else round(float(computed), 4)
    rows.append({"statement in the Info": what, "Info says": info_value, "computed here": shown, "result": "OK" if ok else "DIFFERS"})
check_table = pd.DataFrame(rows)
print(f"{(check_table.result == 'OK').sum()} OK, {(check_table.result == 'DIFFERS').sum()} DIFFERS, of {len(check_table)}")
for _, r in check_table[check_table.result == "DIFFERS"].iterrows():
    print("DIFFERS:", r["statement in the Info"], "| Info:", r["Info says"], "| computed:", r["computed here"])
check_table
""")

md(r"""
## Limits

- **It recomputes the curves; it does not read the model's own run.** The model's curves come from the model's `run curve`. This notebook applies the same rules to the same files independently, in numpy, so agreement with the Info's gaps is a check of both.
- **Only what the article published can be compared.** The article ran one rule for what a removal takes (nothing cascades) and published no random curve for the groups of species. The model's other rules ("activity" and "flow") and its household decisions are not covered.
- **The published curves are read from a figure,** to four decimals; no band around the random means was read, so the random check uses an assumed allowance (0.03 plus two standard errors).
- **The article's Fig. 1 and Table 1, and the text's numbers,** are not in a data file, so they are not recomputed. Four differences the Info lists (Fig. 1; Table 1 for cooperative harvest and trading; the households' count behind the figure's fifth; the text's 66 %) rest on the article, not on this notebook, apart from the 66 % compared in section 3.
- **No claim about any community.** A removal here is a thought experiment on a network of anonymized households.
""")

md(r"""
## How to run it

Run the cells from top to bottom. It needs only pandas, numpy and matplotlib, reads the edge files in the model's `data/alaska/` folder (`../data/alaska/` from this notebook's folder) and the two small files in `analysis/data/`, uses no network and finishes in a few seconds.

To rebuild `data/layer-keys.csv` and the copy of the Fig. 3 table, run `analysis/tools/make_analysis_data.py` from the model folder.
""")

nb = nbf.v4.new_notebook()
nb["cells"] = cells
nb["metadata"] = {"kernelspec": {"display_name": "Python 3", "language": "python", "name": "python3"},
                  "language_info": {"name": "python"}}
nbf.write(nb, here / "alaska-mixed-economies-analysis.ipynb")
print("wrote", len(cells), "cells")
