"""Build analysis/corded-ware-analysis.ipynb (cells only, no outputs).

    python analysis/tools/build_notebook.py
    jupyter nbconvert --to notebook --execute --inplace analysis/corded-ware-analysis.ipynb      # runs it and stores the outputs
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
# Corded Ware households, graves and patrilines: analysis of the claim runs

## What this notebook does

The model's Info tab states what 20 seeded runs of each mechanism found. This notebook recomputes those statements from the saved run tables, shows each one as a table or a picture, and at the end compares every number with the one written in the Info.

It does not run the model. It reads the run-end values the model reported in its claim runs (seeds 1 to 20, default settings, three mechanisms plus one run set with `adorn-daughters?` on) and the paper values the model compares itself with.

A reminder of the three mechanisms, which decide how the early family lines (`R1b-L151`, `Q1b`, `I2`) give way to `R1a-M417`:

- **takeover**: the newcomers are more ambitious and win contests;
- **out-migration**: early-line households leave and newcomers settle the vacated land, with no advantage;
- **drift**: the same small arrival, no advantage, no emigration; chance alone.
""")

md(r"""
## Data

All files are in `analysis/data/`; each has a `.dictionary.toml` that gives its columns, source and license.

| File | What it holds | Source and license |
|---|---|---|
| `claim-runs.csv` | 80 rows: 20 seeds each of takeover, out-migration, drift and takeover with `adorn-daughters?` on. One column per reported value (lineage shares, graves per 25 years, wealth and inequality by phase, ages of the buried, lineage-wealth correlation, reproductive advantage). | The model's own claim runs (NetLogo 7.0.4, run 2026-11-15); GPL-3.0-or-later |
| `nr2026-wealth-summary.csv` | The paper's adult grave wealth by region and phase | Nørtoft and Rohrlach 2026, *Journal of Neolithic Archaeology* 28: 215-263; CC BY 4.0 |
| `nr2026-fig10-age-shares.csv` | The paper's Figure 10: ages of the buried by phase | Same paper; CC BY 4.0 |
| `nr2026-fig12-inequality.csv` | The paper's Figure 12: inequality by region and phase | Same paper; CC BY 4.0 |
| `papac2021-y-summary.csv` | Y-chromosome lineage counts of early and late Bohemian Corded Ware men | Papac et al. 2021, *Science Advances* 7: eabi6941; CC BY-NC 4.0, restated with credit |
""")

code(r"""
import numpy as np
import pandas as pd
import matplotlib.pyplot as plt

plt.rcParams.update({"figure.dpi": 100, "font.size": 9, "axes.spines.top": False, "axes.spines.right": False})

runs = pd.read_csv("data/claim-runs.csv")
wealth = pd.read_csv("data/nr2026-wealth-summary.csv")
ages_paper = pd.read_csv("data/nr2026-fig10-age-shares.csv").set_index("phase")
ineq_paper = pd.read_csv("data/nr2026-fig12-inequality.csv")
papac = pd.read_csv("data/papac2021-y-summary.csv").set_index("group")

MECH = ["takeover", "out-migration", "drift"]
COLOR = {"takeover": "#7b3294", "out-migration": "#1b9e77", "drift": "#a6761d", "takeover-adorn": "#c2a5cf"}
PAPER = "#888888"
PH = ["early", "middle", "late"]
by = {m: runs[runs["mechanism"] == m].reset_index(drop=True) for m in runs["mechanism"].unique()}

# One list of (what, number in the Info, number computed here, how close counts as equal) for the last section.
checks = []

def check(what, info_value, computed, tol=0.0):
    checks.append((what, info_value, computed, tol))

def strip(ax, series, ypos, color, rng):
    ax.scatter(series, ypos + rng.uniform(-0.18, 0.18, len(series)), s=14, color=color, alpha=0.75, linewidths=0)

runs.groupby("mechanism").size().rename("runs").to_frame()
""")

md(r"""
## 1. Two very different stories end the same way

**Claim.** Under takeover, R1a-M417 holds at least 90 % of the men by 2475 BCE in 13 runs of 20; under out-migration, in all 20.
""")

code(r"""
rows = []
for m in MECH:
    s = by[m]["m417_share_2475"]
    rows.append({"mechanism": m, "runs with at least 90 %": int((s >= 0.9).sum()), "median share": round(s.median(), 3),
                 "lowest": round(s.min(), 3), "highest": round(s.max(), 3)})
share_table = pd.DataFrame(rows).set_index("mechanism")
check("takeover: runs with R1a-M417 >= 90 % of men at 2475 BCE", 13, share_table.loc["takeover", "runs with at least 90 %"])
check("out-migration: runs with R1a-M417 >= 90 % of men at 2475 BCE", 20, share_table.loc["out-migration", "runs with at least 90 %"])

fig, ax = plt.subplots(figsize=(7, 3.2))
rng = np.random.default_rng(1)
for i, m in enumerate(MECH):
    strip(ax, by[m]["m417_share_2475"], i, COLOR[m], rng)
    ax.plot([by[m]["m417_share_2475"].median()] * 2, [i - 0.3, i + 0.3], color="black", lw=2)
ax.axvline(0.9, color=PAPER, ls="--")
ax.text(0.9, 2.55, " 90 %", color=PAPER, va="top")
ax.set_yticks(range(3)); ax.set_yticklabels(MECH)
ax.set_xlabel("R1a-M417 share of the men at 2475 BCE (black bar: median)")
ax.set_xlim(-0.02, 1.05)
fig.tight_layout()
share_table
""")

md(r"""
Takeover and out-migration both end with R1a-M417 almost alone in most runs, though takeover misses the mark in 7 of 20. From the share of the men alone the two stories look alike.
""")

md(r"""
## 2. Drift alone almost never does it

**Claim.** Under drift R1a-M417 never reached 90 % (median 19 %), which matches Papac et al.'s finding that chance in a closed population cannot explain the narrowing.
""")

code(r"""
d = by["drift"]["m417_share_2475"]
drift_summary = pd.DataFrame({"runs with at least 90 %": [int((d >= 0.9).sum())], "median share": [round(d.median(), 3)],
                              "highest share in any run": [round(d.max(), 3)]}, index=["drift"])
check("drift: runs with R1a-M417 >= 90 % of men", 0, int((d >= 0.9).sum()))
check("drift: median R1a-M417 share of men, percent", 19, 100 * d.median(), 0.5)

fig, ax = plt.subplots(figsize=(7, 3.0))
for m in MECH:
    v = np.sort(by[m]["m417_share_2475"].to_numpy())
    ax.step(v, np.arange(1, 21) / 20, where="post", color=COLOR[m], label=m, lw=2)
ax.axvline(0.9, color=PAPER, ls="--")
ax.set_xlabel("R1a-M417 share of the men at 2475 BCE")
ax.set_ylabel("share of the 20 runs at or below")
ax.legend(frameon=False, loc="upper left")
fig.tight_layout()
drift_summary
""")

md(r"""
The drift curve climbs at low shares and stops well short of 0.9. In this model chance alone does not narrow the lines in six centuries.
""")

md(r"""
## 3. The order of decline is the clearest difference

**Claim.** Under out-migration the early lines' graves thin out before R1a-M417 arrives, from about 80 men's graves per 25 years to about 28. Under takeover and drift they keep growing until the newcomers come.
""")

code(r"""
rows = []
for m in MECH:
    a, b = by[m]["early_graves_2850_2800"], by[m]["early_graves_2750_2725"]
    rows.append({"mechanism": m, "median 2850-2800 BCE": a.median(), "median 2750-2725 BCE": b.median(),
                 "runs where it fell by 30 % or more": int(((a > 0) & (b <= 0.7 * a)).sum())})
decline = pd.DataFrame(rows).set_index("mechanism")
check("out-migration: early lines' men's graves per 25 years, 2850-2800 BCE (about 80)", 80, decline.loc["out-migration", "median 2850-2800 BCE"], 1.0)
check("out-migration: early lines' men's graves per 25 years, 2750-2725 BCE (about 28)", 28, decline.loc["out-migration", "median 2750-2725 BCE"], 1.0)
check("takeover: early lines' graves keep growing (median later > earlier)", True,
      bool(decline.loc["takeover", "median 2750-2725 BCE"] > decline.loc["takeover", "median 2850-2800 BCE"]))
check("drift: early lines' graves keep growing (median later > earlier)", True,
      bool(decline.loc["drift", "median 2750-2725 BCE"] > decline.loc["drift", "median 2850-2800 BCE"]))

fig, ax = plt.subplots(figsize=(7, 3.4))
for m in MECH:
    a, b = by[m]["early_graves_2850_2800"], by[m]["early_graves_2750_2725"]
    for x, y in zip(a, b):
        ax.plot([0, 1], [x, y], color=COLOR[m], alpha=0.15, lw=1)
    ax.plot([0, 1], [a.median(), b.median()], color=COLOR[m], lw=3, marker="o", label=f"{m} (median)")
ax.set_xticks([0, 1]); ax.set_xticklabels(["2850-2800 BCE", "2750-2725 BCE"])
ax.set_ylabel("early lines' men's graves per 25 years")
ax.legend(frameon=False, loc="upper left")
fig.tight_layout()
decline.round(1)
""")

md(r"""
Only out-migration shows early-line graves falling before the newcomers' share takes over, in all 20 runs. This is the one observable that separates the mechanisms, and it needs dated genomes from before R1a-M417 arrives.
""")

md(r"""
## 4. The graves get richer in every mechanism

**Claim.** Mean adult grave wealth rises from early to middle to late in 17 to 20 runs of 20, as in the paper.
""")

code(r"""
rows = []
for m in MECH:
    b = by[m]
    rows.append({"mechanism": m, "runs with early < middle < late": int(((b.early_mean < b.middle_mean) & (b.middle_mean < b.late_mean)).sum()),
                 "median early": b.early_mean.median(), "median middle": b.middle_mean.median(), "median late": b.late_mean.median()})
rise = pd.DataFrame(rows).set_index("mechanism")
check("fewest runs of 20 (over the three mechanisms) where mean adult wealth rises early < middle < late", 17, int(rise["runs with early < middle < late"].min()))
check("most runs of 20 (over the three mechanisms) where mean adult wealth rises early < middle < late", 20, int(rise["runs with early < middle < late"].max()))

fig, ax = plt.subplots(figsize=(7, 3.4))
for m in MECH:
    q = [by[m][f"{p}_mean"].quantile([0.25, 0.5, 0.75]).to_numpy() for p in PH]
    q = np.array(q)
    ax.errorbar(np.arange(3) + 0.08 * (MECH.index(m) - 1), q[:, 1], yerr=[q[:, 1] - q[:, 0], q[:, 2] - q[:, 1]], color=COLOR[m],
                marker="o", capsize=3, lw=2, label=m)
ax.set_xticks(range(3)); ax.set_xticklabels(PH)
ax.set_ylabel("mean adult grave wealth (0 to 6 scale)")
ax.set_title("median and quartiles of 20 runs", fontsize=9)
ax.legend(frameon=False, loc="upper left")
fig.tight_layout()
rise.round(2)
""")

md(r"""
In the paper the mean adult wealth is 0.12, 0.26 and 0.31 on its own scale (0 to 1 per measure, not the model's 0 to 6), so only the direction and the relative rise compare, not the level. The second table below puts both on the same footing, relative to the early phase: the model's rise (about 1.1 to 1.2 times by the late phase) is much smaller than the paper's (about 2.6 times).
""")

code(r"""
paper_mean = wealth[wealth.region == "Bohemia"].set_index("phase")["mean"].reindex(PH)
model_mean = pd.Series({p: by["takeover"][f"{p}_mean"].median() for p in PH})
rel = pd.DataFrame({"paper (Bohemia)": paper_mean / paper_mean["early"],
                    "model, takeover": model_mean / model_mean["early"],
                    "model, out-migration": pd.Series({p: by["out-migration"][f"{p}_mean"].median() for p in PH}) / by["out-migration"]["early_mean"].median(),
                    "model, drift": pd.Series({p: by["drift"][f"{p}_mean"].median() for p in PH}) / by["drift"]["early_mean"].median()})
rel.round(2)
""")

md(r"""
## 5. Richer R1a-M417 graves do not prove a takeover

**Claim.** The middle phase's R1a-M417 men's graves were clearly richer than the others' (rank-biserial correlation 0.3 or more) in 15 out-migration runs of 20, but in only 7 takeover runs.
""")

code(r"""
rows = []
for m in MECH:
    r = by[m]["lineage_wealth_rbc"]
    rows.append({"mechanism": m, "runs with correlation of 0.3 or more": int((r >= 0.3).sum()), "median correlation": round(r.median(), 2)})
rbc_table = pd.DataFrame(rows).set_index("mechanism")
check("out-migration: runs with R1a-M417 men's middle-phase graves clearly richer (correlation >= 0.3)", 15, rbc_table.loc["out-migration", "runs with correlation of 0.3 or more"])
check("takeover: runs with R1a-M417 men's middle-phase graves clearly richer (correlation >= 0.3)", 7, rbc_table.loc["takeover", "runs with correlation of 0.3 or more"])

fig, ax = plt.subplots(figsize=(7, 3.2))
rng = np.random.default_rng(2)
for i, m in enumerate(MECH):
    strip(ax, by[m]["lineage_wealth_rbc"], i, COLOR[m], rng)
    ax.plot([by[m]["lineage_wealth_rbc"].median()] * 2, [i - 0.3, i + 0.3], color="black", lw=2)
ax.axvline(0.3, color=PAPER, ls="--")
ax.text(0.3, 2.55, " 0.3", color=PAPER, va="top")
ax.set_yticks(range(3)); ax.set_yticklabels(MECH)
ax.set_xlabel("rank-biserial correlation of R1a-M417 men's grave wealth vs others' (middle phase)")
fig.tight_layout()
rbc_table
""")

md(r"""
The link between lineage and wealth is stronger under out-migration than under takeover. A richer R1a-M417 middle phase in future genomes would therefore not by itself favor the paper's reading.
""")

md(r"""
## 6. A "selection" estimate cannot tell them apart either

**Claim.** Counting sons per man the way a closed-population model does, R1a-M417 men raised about 29 % more sons under out-migration and about 3 % more under takeover. Papac et al.'s interval is 4.12 % to 44.42 %, and their estimate of about 16 % fits the out-migration runs better.
""")

code(r"""
LO, HI = 0.0412, 0.4442   # Papac et al.'s interval, as the model quotes it
rows = []
for m in MECH:
    a = by[m]["reproductive_advantage"]
    rows.append({"mechanism": m, "median advantage": round(a.median(), 3), "lowest": round(a.min(), 3), "highest": round(a.max(), 3),
                 "runs inside the interval": int(((a >= LO) & (a <= HI)).sum())})
adv_table = pd.DataFrame(rows).set_index("mechanism")
check("out-migration: median extra sons of R1a-M417 men, percent (about 29)", 29, 100 * adv_table.loc["out-migration", "median advantage"], 0.5)
check("takeover: median extra sons of R1a-M417 men, percent (about 3)", 3, 100 * adv_table.loc["takeover", "median advantage"], 0.5)
check("out-migration median is closer than takeover's to Papac et al.'s 16 % estimate", True,
      bool(abs(adv_table.loc["out-migration", "median advantage"] - 0.16) < abs(adv_table.loc["takeover", "median advantage"] - 0.16)))

fig, ax = plt.subplots(figsize=(7, 3.2))
rng = np.random.default_rng(3)
ax.axvspan(LO, HI, color=PAPER, alpha=0.2)
ax.axvline(0.16, color=PAPER, ls="--")
for i, m in enumerate(MECH):
    strip(ax, by[m]["reproductive_advantage"], i, COLOR[m], rng)
    ax.plot([by[m]["reproductive_advantage"].median()] * 2, [i - 0.3, i + 0.3], color="black", lw=2)
ax.set_ylim(-0.6, 2.9)
ax.text(0.17, 2.85, "Papac et al.: interval (band), 16 % (dashed)", color="#555555", va="top")
ax.set_yticks(range(3)); ax.set_yticklabels(MECH)
ax.set_xlabel("extra sons per man-generation, R1a-M417 vs others, 2725-2475 BCE (1 = 100 %)")
fig.tight_layout()
adv_table
""")

md(r"""
The 16 % estimate is quoted from Papac et al. (2021); it is not in a shipped data file, so it is not recomputed here. The band is the interval the model used as its pass mark. Under out-migration nobody has an advantage, yet newcomers on emptied land raise more sons and the estimate falls in the paper's interval; under takeover, where one line has an advantage, it mostly does not.
""")

md(r"""
## 7. Small samples cannot see much

**Claim.** Six middle-phase men's graves showed the lineage-wealth link in only 6 takeover runs of 20. Early samples of 11 men held 0 to 3 R1a-M417 under takeover and 1 to 8 under out-migration; Papac et al. found 3.
""")

code(r"""
t6 = int((by["takeover"]["small_sample_rbc6"] >= 0.3).sum())
check("takeover: runs where 6 middle-phase men's graves show the link (correlation >= 0.3)", 6, t6)
rows = []
for m in MECH:
    e = by[m]["adna_m417_early"]
    rows.append({"mechanism": m, "R1a-M417 among 11 early men: lowest": int(e.min()), "median": e.median(), "highest": int(e.max()),
                 "runs with exactly 3 (Papac et al.)": int((e == 3).sum()),
                 "late sample: runs with 10 or 11 of 11": int((by[m]["adna_m417_late"] >= 10).sum())})
sample_table = pd.DataFrame(rows).set_index("mechanism")
papac[["men", "r1a_m417", "lineages"]]
""")

code(r"""
fig, ax = plt.subplots(figsize=(7, 3.2))
w = 0.27
for k, m in enumerate(MECH):
    e = by[m]["adna_m417_early"].astype(int)
    counts = [(e == v).sum() for v in range(0, 10)]
    ax.bar(np.arange(10) + (k - 1) * w, counts, width=w, color=COLOR[m], label=m)
ax.axvline(3, color=PAPER, ls="--")
ax.text(3.1, ax.get_ylim()[1] * 0.97, "Papac et al.: 3 of 11", color="#555555", va="top")
ax.set_xlabel("R1a-M417 men in a sample of 11 early men's graves")
ax.set_ylabel("runs of 20")
ax.legend(frameon=False, loc="upper right")
fig.tight_layout()
sample_table
""")

md(r"""
With 11 early genomes, takeover mostly gives fewer R1a-M417 men than Papac et al. found and out-migration gives more, so a sample this small leans on chance as much as on the mechanism. The first table (Papac et al.'s counts) is the real data being compared.
""")

md(r"""
## 8. The graves keep some trace of the mechanism

**Claim.** Wealth over time differed somewhat between takeover and out-migration in the model, for example in the middle phase's mean and in the late children's graves.
""")

code(r"""
rows = []
for p in PH:
    for k, name in (("mean", "adult mean"), ("abs", "adult absolute Gini"), ("top10", "adult top-10 % share"), ("cabs", "non-adults' absolute Gini")):
        a, b = by["takeover"][f"{p}_{k}"], by["out-migration"][f"{p}_{k}"]
        sd = np.sqrt((a.var(ddof=1) + b.var(ddof=1)) / 2)
        rows.append({"phase": p, "measure": name, "takeover mean": a.mean(), "out-migration mean": b.mean(),
                     "difference (out-migration minus takeover)": b.mean() - a.mean(), "pooled SD": sd,
                     "closer than one SD": bool(abs(b.mean() - a.mean()) < sd)})
trace = pd.DataFrame(rows)
mid = trace[(trace.phase == "middle") & (trace.measure == "adult mean")].iloc[0]
late_c = trace[(trace.phase == "late") & (trace.measure == "non-adults' absolute Gini")].iloc[0]
check("middle-phase mean: out-migration higher than takeover by more than one SD", True,
      bool(mid["difference (out-migration minus takeover)"] > mid["pooled SD"]))
check("late non-adults' absolute Gini: takeover higher than out-migration by more than one SD", True,
      bool(-late_c["difference (out-migration minus takeover)"] > late_c["pooled SD"]))

fig, axs = plt.subplots(1, 2, figsize=(7, 3.2))
for ax, (k, title) in zip(axs, (("mean", "adult mean wealth"), ("cabs", "non-adults' absolute Gini"))):
    for m in ("takeover", "out-migration"):
        q = np.array([by[m][f"{p}_{k}"].quantile([0.25, 0.5, 0.75]).to_numpy() for p in PH])
        ax.errorbar(range(3), q[:, 1], yerr=[q[:, 1] - q[:, 0], q[:, 2] - q[:, 1]], color=COLOR[m], marker="o", capsize=3, lw=2, label=m)
    ax.set_xticks(range(3)); ax.set_xticklabels(PH); ax.set_title(title, fontsize=9)
axs[0].legend(frameon=False)
fig.tight_layout()
trace.round(3)
""")

md(r"""
In 9 of the 12 measure-and-phase cells the two mechanisms differ by more than one SD; the middle-phase mean and the late non-adults' absolute Gini are among them. The model's graves do carry some trace of how the lines narrowed; whether that survives the paper's sample sizes is a separate question this notebook does not answer.
""")

md(r"""
## 9. Patterns the model does not reproduce

**Claim.** The model's graves do not reproduce the paper's rise in absolute inequality, its change in the ages of the buried (most older adults early, young adults in the middle phase), or a clear effect of investing in daughters.

The absolute Gini is the Gini times the mean wealth. In the paper it rises from the early to the middle phase.
""")

code(r"""
paper_abs = ineq_paper[ineq_paper.region == "Bohemia"].set_index("phase")["absolute_mean"].reindex(PH)
abs_rel = pd.DataFrame({"paper (Bohemia)": paper_abs / paper_abs["early"]})
for m in MECH:
    med = pd.Series({p: by[m][f"{p}_abs"].median() for p in PH})
    abs_rel[f"model, {m}"] = med / med["early"]

fig, ax = plt.subplots(figsize=(7, 3.2))
ax.plot(range(3), abs_rel["paper (Bohemia)"], color=PAPER, marker="s", lw=2.5, label="paper (Bohemia)")
for m in MECH:
    ax.plot(range(3), abs_rel[f"model, {m}"], color=COLOR[m], marker="o", lw=2, label=m)
ax.axhline(1, color="#cccccc", lw=1)
ax.set_xticks(range(3)); ax.set_xticklabels(PH)
ax.set_ylabel("absolute Gini, relative to the early phase")
ax.legend(frameon=False, ncol=2)
fig.tight_layout()
k4 = {m: int(((by[m].middle_abs > by[m].early_abs) & (by[m].late_abs >= 0.9 * by[m].middle_abs) & (by[m].early_gini > by[m].middle_gini)).sum()) for m in MECH}
print("runs showing the paper's pattern (relative Gini falls, absolute Gini rises then holds), of 20:", k4)
abs_rel.round(2)
""")

md(r"""
In the paper the absolute Gini rises by about a third between the early and middle phases. The model's median stays about flat or falls in every mechanism (0.91 to 1.02 of the early value): the six-measure Gini is small (0.12 to 0.16) and falls as fast as the mean rises.

The ages of the buried, in percent, as a model median against the paper's Figure 10:
""")

code(r"""
AG = ["infans", "juvenis", "adultus", "maturus"]
rows = []
for p in PH:
    rows.append([f"{p}, paper"] + [ages_paper.loc[p, f"{a}_pct"] for a in AG])
    rows.append([f"{p}, model (takeover median)"] + [by["takeover"][f"ages_{p}_{a}"].median() for a in AG])
age_table = pd.DataFrame(rows, columns=["phase and source"] + AG).set_index("phase and source")

fig, axs = plt.subplots(1, 3, figsize=(7, 3.0), sharey=True)
for ax, p in zip(axs, PH):
    x = np.arange(4)
    ax.bar(x - 0.2, [ages_paper.loc[p, f"{a}_pct"] for a in AG], width=0.4, color=PAPER, label="paper")
    ax.bar(x + 0.2, [by["takeover"][f"ages_{p}_{a}"].median() for a in AG], width=0.4, color=COLOR["takeover"], label="model (takeover)")
    ax.set_xticks(x); ax.set_xticklabels(["inf.", "juv.", "ad.", "mat."]); ax.set_title(p, fontsize=9)
axs[0].set_ylabel("percent of the buried")
axs[0].legend(frameon=False, fontsize=8)
fig.tight_layout()
k5 = int(sum(1 for _, r in by["takeover"].iterrows()
             if r.ages_early_maturus == max(r[f"ages_early_{a}"] for a in AG) and r.ages_middle_adultus == max(r[f"ages_middle_{a}"] for a in AG)
             and r.ages_middle_adultus >= 45 and r.ages_late_infans > r.ages_middle_infans))
print("takeover runs showing the paper's age pattern, of 20:", k5)
age_table.round(1)
""")

md(r"""
The model's age shares barely change between phases, and far too many juveniles die in it (22 to 26 % against 8 to 12 % in the paper), so the middle-phase peak of young adults does not appear.

The last pattern is the effect of investing in daughters (`adorn-daughters?`). With it on, a girl has the richest late child grave in 20 runs of 20, but also in 14 of 20 with it off, because girls' ornaments come in many pieces.
""")

code(r"""
on, off = by["takeover-adorn"], by["takeover"]
girls = pd.DataFrame({"runs of 20 where the richest late child grave is a girl's": [int((on.richest_late_child_is_girl == 1).sum()), int((off.richest_late_child_is_girl == 1).sum())],
                      "median late non-adults' absolute Gini": [on.late_cabs.median(), off.late_cabs.median()]},
                     index=["adorn-daughters? on", "adorn-daughters? off"])
check("takeover, adorn-daughters? on: runs where the richest late child grave is a girl's", 20, int(girls.iloc[0, 0]))
check("takeover, adorn-daughters? off: runs where the richest late child grave is a girl's", 14, int(girls.iloc[1, 0]))
girls.round(2)
""")

md(r"""
The switch raises the non-adults' absolute inequality, which is the paper's pattern, but it does not change who has the richest child grave.
""")

md(r"""
## Check against the Info

Each line compares a number written in the Info tab with the value computed above. A value written as "about" counts as equal when it agrees within the stated tolerance (rounding).
""")

code(r"""
rows = []
for what, info_value, computed, tol in checks:
    if isinstance(info_value, bool):
        ok = bool(computed) == info_value
    else:
        ok = abs(float(computed) - float(info_value)) <= tol + 1e-9
    shown = computed if isinstance(computed, (bool, int, np.integer)) else round(float(computed), 2)
    rows.append({"statement in the Info": what, "Info says": info_value, "computed here": shown, "result": "OK" if ok else "DIFFERS"})
check_table = pd.DataFrame(rows)
print(f"{(check_table.result == 'OK').sum()} OK, {(check_table.result == 'DIFFERS').sum()} DIFFERS, of {len(check_table)}")
for _, r in check_table[check_table.result == "DIFFERS"].iterrows():
    print("DIFFERS:", r["statement in the Info"], "| Info:", r["Info says"], "| computed:", r["computed here"])
check_table
""")

md(r"""
Not recomputed here: Papac et al.'s estimate of about 16 % (quoted from the paper, not in a shipped file), and the paper's own mean wealth values, which are read directly from the data file in section 4.
""")

md(r"""
## Limits

- **It reads saved results; it does not run the model.** Every number comes from the 20 seeded runs per mechanism at the default settings. Other settings or seeds would give other numbers.
- **Run-end summaries only.** The saved tables hold one value per run, not the people, graves or year-by-year shares. The Info's "lines over time" plot and the pictures of the basin cannot be redrawn from them.
- **The paper's values are summaries.** The grave-by-grave table of Nørtoft and Rohrlach (2026) is not shipped, so the model's graves are compared with the paper's published means, shares and Figures 10 and 12, not scored side by side here.
- **A small real sample.** Papac et al.'s 11 early and 11 late men are the only genomes compared; they come almost all from one cemetery.
- **The model's graves are performance.** A grave score measures display at the funeral, not lived wealth.
""")

md(r"""
## How to run it

Run the cells from top to bottom. It needs only pandas, numpy and matplotlib, reads only the files in `analysis/data/`, uses no network and finishes in a few seconds.

To rebuild `claim-runs.csv` from the model's claim-run tables, run `analysis/tools/make_analysis_data.py` from the model folder.
""")

nb = nbf.v4.new_notebook()
nb["cells"] = cells
nb["metadata"] = {"kernelspec": {"display_name": "Python 3", "language": "python", "name": "python3"},
                  "language_info": {"name": "python"}}
nbf.write(nb, here / "corded-ware-analysis.ipynb")
print("wrote", here / "corded-ware-analysis.ipynb", len(cells), "cells")
