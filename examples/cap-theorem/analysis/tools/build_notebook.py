"""Build analysis/cap-theorem-analysis.ipynb (without outputs); run it with any Jupyter kernel afterwards to fill in the outputs."""
import pathlib

import nbformat as nbf

out = pathlib.Path(__file__).resolve().parents[1] / "cap-theorem-analysis.ipynb"
cells = []


def md(s):
    cells.append(nbf.v4.new_markdown_cell(s.strip("\n")))


def code(s):
    cells.append(nbf.v4.new_code_cell(s.strip("\n")))


md("""
# The CAP theorem: analysis of the claim runs

## What this notebook does

The model's Info says what happens to five replicas that share one number when the network is cut, under two policies: **AP** (always answer) and **CP** (ask a majority first). It states ten claims, written down with pass marks before the runs, from 20 seeds of 1000 ticks each.

This notebook reads the saved tables of those runs and recomputes every number the Info quotes. It does not run the model. Each section states one finding, computes it, and shows a table or picture. The last section compares each computed number with the one written in the Info.
""")

md("""
## Data

All files are in `data/`, one data dictionary (`.dictionary.toml`) beside each.

| File | What it is |
|---|---|
| `claims-ap-cut.csv` | AP, cut at tick 300, healed at 700, seeds 1 to 20 |
| `claims-cp-cut.csv` | CP, same cut, seeds 1 to 20 |
| `claims-ap-whole.csv` | AP, network never cut, seeds 1 to 20 |
| `claims-cp-whole.csv` | CP, network never cut, seeds 1 to 20 |
| `determinism-1.csv`, `determinism-2.csv` | Two repeats of seeds 1 to 3 under each policy |

Source: headless BehaviorSpace runs of the model in NetLogo 7.0.4. License: GPL-3.0-or-later, the model's own license. No outside data.
""")

code("""
import csv, json, statistics
import numpy as np
import pandas as pd
import matplotlib
import matplotlib.pyplot as plt

AP_COLOR, CP_COLOR = "#e8822a", "#2f6db5"
plt.rcParams.update({"figure.dpi": 100, "axes.spines.top": False, "axes.spines.right": False})

def load(name):
    with open(f"data/{name}.csv", encoding="utf-8", newline="") as f:
        rows = list(csv.reader(f))
    h = next(i for i, r in enumerate(rows) if r and r[0] == "[run number]")
    return [dict(zip(rows[h], r)) for r in rows[h + 1:] if r and r[0].isdigit()]

def lst(s):
    return json.loads(s.replace(" ", ","))

raw = {n: load(n) for n in ["claims-ap-cut", "claims-cp-cut", "claims-ap-whole", "claims-cp-whole"]}

def frame(rows):
    d = pd.DataFrame(rows)
    num = ["seed", "answered", "refused", "stale-reads", "reads-answered", "lost-writes", "refused-minority",
           "refused-majority", "partition-stale-fraction", "window-reads", "window-stale", "window-stale-fraction",
           "mean-response", "converge-ticks"]
    for c in num:
        d[c] = pd.to_numeric(d[c])
    for c in ["answered-by-phase", "refused-by-phase", "reads-by-phase", "stale-by-phase"]:
        d[c] = d[c].map(lst)
    return d.set_index("seed")

apc, cpc, apw, cpw = (frame(raw[n]) for n in ["claims-ap-cut", "claims-cp-cut", "claims-ap-whole", "claims-cp-whole"])
print({n: len(r) for n, r in raw.items()})
""")

md("""
Every run has three **phases**, by the tick a request was sent: before the cut (0), during the cut (1), after the heal (2). The "by phase" columns are lists of three numbers in that order. In the "whole" runs the network is never cut, so the middle phase simply covers ticks 300 to 700 with nothing wrong.
""")

# --- section 1
md("""
## 1. CP never gives a stale read

**Claim (C1).** Stale read: a read that returns something older than a write already acknowledged when the read was sent. A system with consistency (C) has none. CP had none in all 20 seeds, with and without a cut.
""")
code("""
c1 = pd.DataFrame({
    "seeds with 0 stale reads (of 20)": [(cpc["stale-reads"] == 0).sum(), (cpw["stale-reads"] == 0).sum(),
                                         (apc["stale-reads"] == 0).sum(), (apw["stale-reads"] == 0).sum()],
    "total stale reads, 20 seeds": [cpc["stale-reads"].sum(), cpw["stale-reads"].sum(),
                                    apc["stale-reads"].sum(), apw["stale-reads"].sum()],
}, index=["CP, cut", "CP, whole", "AP, cut", "AP, whole"])
c1
""")
md("CP's consistency is not affected by the cut: not one stale read in either CP row. AP is stale in both, which is the subject of section 4.")

# --- section 2
md("""
## 2. CP refuses only where it has to; AP never refuses

**Claims (C2, C3).** CP refuses requests only to clients of the two cut-off replicas (the minority), and about 37% of all requests during the cut were refused. AP never refused, with or without a cut.
""")
code("""
cut_phase_refused = cpc["refused-by-phase"].map(lambda l: l[1])
cut_phase_answered = cpc["answered-by-phase"].map(lambda l: l[1])
refused_share = cut_phase_refused / (cut_phase_refused + cut_phase_answered)
c2 = pd.DataFrame({
    "refused (CP, cut), min": [cpc["refused"].min()], "max": [cpc["refused"].max()],
    "seeds with refused > 0": [(cpc["refused"] > 0).sum()],
    "seeds with 0 majority-side refusals": [(cpc["refused-majority"] == 0).sum()],
    "median share refused during the cut": [round(refused_share.median(), 3)],
    "AP-cut seeds with 0 refusals": [(apc["refused"] == 0).sum()],
    "AP-whole seeds with 0 refusals": [(apw["refused"] == 0).sum()],
    "CP-whole seeds with 0 refusals": [(cpw["refused"] == 0).sum()],
})
c2.T.rename(columns={0: "value"})
""")
md("A refusal in CP always lands on the minority side: the replicas that cannot reach three of five. The two cut-off replicas hold 4 of the 10 clients, so a refused share near 37% fits a minority that is refused almost every time it asks.")

# --- section 3
md("""
## 3. AP is stale during the cut, and more so than with the network whole

**Claims (C4, C6).** AP gave stale reads during the cut in 20 of 20 seeds (52 to 85 per run). The median share of stale reads rose from 19% with the network whole to 55% during the cut, higher in 20 of 20 seeds.
""")
code("""
ap_stale_cut = apc["stale-by-phase"].map(lambda l: l[1])
share_cut = apc["partition-stale-fraction"]
share_whole = apw["window-stale-fraction"]
c3 = pd.DataFrame({"AP, cut (ticks 300 to 700)": share_cut.describe(), "AP, whole (same ticks)": share_whole.describe()}).round(3)
print("stale reads in the cut phase per seed: min", ap_stale_cut.min(), "max", ap_stale_cut.max(),
      "| seeds with at least one:", (ap_stale_cut > 0).sum())
print("seeds where the cut share is higher than the whole share:", (share_cut > share_whole).sum(), "of 20")
c3
""")
code("""
fig, ax = plt.subplots(figsize=(6.5, 3.4))
seeds = np.arange(1, 21)
ax.plot(seeds, share_whole.loc[seeds], "o-", color="#888888", label="network whole", ms=4)
ax.plot(seeds, share_cut.loc[seeds], "o-", color=AP_COLOR, label="network cut", ms=4)
ax.set_xlabel("Seed"); ax.set_ylabel("Share of AP reads that were stale")
ax.yaxis.set_major_formatter(matplotlib.ticker.PercentFormatter(1.0)); ax.set_ylim(0, 0.8)
ax.set_xticks([1, 5, 10, 15, 20]); ax.grid(axis="y", color="#dddddd"); ax.legend(frameon=False)
ax.set_title("AP, ticks 300 to 700, one point per seed", fontsize=10)
fig.tight_layout()
""")
md("Every seed sits higher with the cut. The whole-network level is not zero: a new value needs `link-delay` ticks to cross, and a read in that gap is stale (the PACELC point).")

# --- section 4
md("""
## 4. The two policies sit at opposite corners

**Picture in the Info.** Each dot is one seed: the share of reads that were stale while the network was cut (left) and the share of requests refused (right).
""")
code("""
def refused_share_of(d):
    r = d["refused-by-phase"].map(lambda l: l[1]); a = d["answered-by-phase"].map(lambda l: l[1])
    return r / (r + a).clip(lower=1)
def stale_share_of(d):
    return d["stale-by-phase"].map(lambda l: l[1]) / d["reads-by-phase"].map(lambda l: max(1, l[1]))

fig, axes = plt.subplots(1, 2, figsize=(8, 3.4))
for ax, title, f in ((axes[0], "Reads that were stale", stale_share_of), (axes[1], "Requests refused", refused_share_of)):
    for i, (label, d, color) in enumerate((("AP", apc, AP_COLOR), ("CP", cpc, CP_COLOR))):
        ys = f(d).sort_index().values
        xs = [i + (j - 9.5) * 0.025 for j in range(len(ys))]
        ax.scatter(xs, ys, s=22, color=color, alpha=0.85)
        ax.plot([i - 0.3, i + 0.3], [np.median(ys)] * 2, color="#333333", lw=1.5)
    ax.set_xticks([0, 1], ["AP", "CP"]); ax.set_xlim(-0.6, 1.6); ax.set_ylim(0, 1)
    ax.set_title(title + "\\nwhile the network was cut", fontsize=10)
    ax.yaxis.set_major_formatter(matplotlib.ticker.PercentFormatter(1.0)); ax.grid(axis="y", color="#dddddd")
fig.text(0.5, 0.01, "20 seeds each, cut at tick 300, healed at tick 700; a dot is one seed, the bar its median",
         ha="center", fontsize=8, color="#555555")
fig.tight_layout(rect=(0, 0.05, 1, 1))
""")
md("AP never refuses and is often stale; CP is never stale and refuses roughly a third of requests. No seed lands in the middle: each policy keeps one of C and A and gives up the other.")

# --- section 5
md("""
## 5. With the network whole, CP has both C and A, and costs time

**Claims (C5, C7).** With no cut, CP had no stale reads and no refusals in 20 of 20 seeds. Consistency costs time: CP took 27 ticks per request and AP 3, in 20 of 20.
""")
code("""
c5 = pd.DataFrame({
    "CP whole": [(cpw["stale-reads"].eq(0) & cpw["refused"].eq(0)).sum(), cpw["mean-response"].min(), cpw["mean-response"].max()],
    "AP whole": [(apw["stale-reads"].eq(0) & apw["refused"].eq(0)).sum(), apw["mean-response"].min(), apw["mean-response"].max()],
}, index=["seeds with no stale read and no refusal", "mean response, min (ticks)", "mean response, max (ticks)"])
print("seeds where CP mean response is above AP's and at least 4 x link-delay (24):",
      ((cpw["mean-response"] > apw["mean-response"]) & (cpw["mean-response"] >= 24)).sum(), "of 20")
c5
""")
md("""
The times are exact because hops are fixed. A CP request takes $1 + 4 \\times 6 + 2 = 27$ ticks (one tick to send, four hops of `link-delay` = 6 for the two rounds, two ticks to answer); an AP request takes $1 + 2 = 3$.
""")

# --- section 6
md("""
## 6. Lost writes come from AP's copying delay, not from the cut

**Claim (C8).** AP lost 11 to 29 writes per run with a cut, and CP lost none (20 of 20). But AP lost about as many with the network whole (18 to 36). A lost write is an acknowledged write overwritten by a writer who never saw it.
""")
code("""
c6 = pd.DataFrame({
    "min": [apc["lost-writes"].min(), apw["lost-writes"].min(), cpc["lost-writes"].min(), cpw["lost-writes"].min()],
    "median": [apc["lost-writes"].median(), apw["lost-writes"].median(), cpc["lost-writes"].median(), cpw["lost-writes"].median()],
    "max": [apc["lost-writes"].max(), apw["lost-writes"].max(), cpc["lost-writes"].max(), cpw["lost-writes"].max()],
    "seeds with 0 lost": [(d["lost-writes"] == 0).sum() for d in (apc, apw, cpc, cpw)],
}, index=["AP, cut", "AP, whole", "CP, cut", "CP, whole"])
c6
""")
code("""
fig, ax = plt.subplots(figsize=(6.5, 3.2))
data = [apw["lost-writes"], apc["lost-writes"]]
ax.boxplot(data, tick_labels=["AP, whole", "AP, cut"], vert=False, widths=0.5)
ax.set_xlabel("Lost writes per run (20 seeds)"); ax.grid(axis="x", color="#dddddd")
fig.tight_layout()
""")
md("The two boxes overlap and the whole-network one sits higher. At these settings the cut does not create the lost writes; two writes falling within one propagation delay do.")

# --- section 7
md("""
## 7. After the heal, AP converges quickly

**Claim (C9).** AP converged after the heal within 6 to 26 ticks (median 8), in 20 of 20 seeds.
""")
code("""
conv = apc["converge-ticks"]
print("ticks to converge: min", conv.min(), "max", conv.max(), "median", conv.median(),
      "| seeds within 150 ticks:", ((conv >= 0) & (conv <= 150)).sum(), "of 20")
fig, ax = plt.subplots(figsize=(6.5, 3.2))
ax.hist(conv, bins=range(0, 30, 2), color=AP_COLOR, edgecolor="white")
ax.set_xlabel("Ticks from the heal until every replica is up to date"); ax.set_ylabel("Seeds")
fig.tight_layout()
""")
md("Most seeds converge within about ten ticks, a few catch-up rounds; none takes longer than 26.")

# --- section 8
md("""
## 8. The same seed gives the same run

**Claim (C10).** Two runs of seeds 1 to 3 under each policy were identical in every number.
""")
code("""
d1, d2 = load("determinism-1"), load("determinism-2")
same = [a == b for a, b in zip(d1, d2)]
print("runs:", len(d1), "| identical:", sum(same), "| columns compared:", len(d1[0]) - 2,
      "(all columns except the run number and the step)")
pd.DataFrame({"policy": [r["policy"] for r in d1], "seed": [r["seed"] for r in d1], "identical": same})
""")

# --- check
md("## Check against the Info")
code("""
checks = []
def check(label, info, got, ok):
    checks.append((label, info, got, "OK" if ok else "DIFFERS"))

seeds = range(1, 21)
check("C1 CP never stale (cut, whole)", "20 of 20 each", f'{(cpc["stale-reads"]==0).sum()} / {(cpw["stale-reads"]==0).sum()}',
      (cpc["stale-reads"] == 0).all() and (cpw["stale-reads"] == 0).all())
check("C2 CP refused in seeds", "20 of 20", f'{(cpc["refused"]>0).sum()}', (cpc["refused"] > 0).all())
check("C2 only minority-side clients", "20 of 20", f'{(cpc["refused-majority"]==0).sum()}', (cpc["refused-majority"] == 0).all())
check("C2 share refused during the cut (median)", "about 37%", f"{refused_share.median():.1%}", round(refused_share.median() * 100) == 37)
check("C3 AP never refused (cut, whole)", "20 of 20 each", f'{(apc["refused"]==0).sum()} / {(apw["refused"]==0).sum()}',
      (apc["refused"] == 0).all() and (apw["refused"] == 0).all())
check("C4 AP stale reads in the cut, seeds", "20 of 20", f"{(ap_stale_cut>0).sum()}", (ap_stale_cut > 0).all())
check("C4 AP stale reads per run, range", "52 to 85", f"{ap_stale_cut.min()} to {ap_stale_cut.max()}",
      (ap_stale_cut.min(), ap_stale_cut.max()) == (52, 85))
check("C5 CP whole: no stale, no refusal", "20 of 20", f'{(cpw["stale-reads"].eq(0) & cpw["refused"].eq(0)).sum()}',
      (cpw["stale-reads"].eq(0) & cpw["refused"].eq(0)).all())
check("C6 median stale share, whole", "19%", f"{share_whole.median():.1%}", round(share_whole.median() * 100) == 19)
check("C6 median stale share, cut", "55%", f"{share_cut.median():.1%}", round(share_cut.median() * 100) == 55)
check("C6 cut higher than whole, seeds", "20 of 20", f"{(share_cut>share_whole).sum()}", (share_cut > share_whole).all())
check("C7 CP ticks per request", "27", f'{cpw["mean-response"].min():g} to {cpw["mean-response"].max():g}',
      cpw["mean-response"].eq(27).all())
check("C7 AP ticks per request", "3", f'{apw["mean-response"].min():g} to {apw["mean-response"].max():g}',
      apw["mean-response"].eq(3).all())
check("C8 AP lost writes with a cut", "11 to 29", f'{apc["lost-writes"].min()} to {apc["lost-writes"].max()}',
      (apc["lost-writes"].min(), apc["lost-writes"].max()) == (11, 29))
check("C8 CP lost writes (cut, whole)", "none, 20 of 20", f'{(cpc["lost-writes"]==0).sum()} / {(cpw["lost-writes"]==0).sum()}',
      (cpc["lost-writes"] == 0).all() and (cpw["lost-writes"] == 0).all())
check("C8 AP lost writes, network whole", "18 to 36", f'{apw["lost-writes"].min()} to {apw["lost-writes"].max()}',
      (apw["lost-writes"].min(), apw["lost-writes"].max()) == (18, 36))
check("C9 AP convergence range", "6 to 26", f"{conv.min()} to {conv.max()}", (conv.min(), conv.max()) == (6, 26))
check("C9 AP convergence median", "8", f"{conv.median():g}", conv.median() == 8)
check("C10 identical repeats", "6 of 6", f"{sum(same)} of {len(same)}", len(same) == 6 and all(same))
res = pd.DataFrame(checks, columns=["Number", "Info says", "Computed", "Result"])
print(res["Result"].value_counts().to_dict())
res
""")

md("""
## Limits

- **Pictures at one moment are not reproduced.** The Info's pictures of tick 500 (for example x = 50 on the left and 53 and 54 on the right under AP) and of the whole screen at tick 120 come from single seed-1 runs with frame exports. The saved tables hold only end-of-run summaries, so those values cannot be recomputed here; they would need a run.
- **Summaries, not histories.** The tables give counts per phase, not per-tick series, so no curve over time is drawn.
- **One setting.** All runs use the default settings (5 replicas, `link-delay` 6, `minority-size` 2). The Info's "Things to try" (other cuts, slower networks, impatient CP) are explorations, not recorded claims.
- **Illustration, not proof.** The runs show two common designs behaving as the theorem says; they do not prove it for every system.

## How to run it

Run the cells from top to bottom. It reads only the files in `data/`, needs no network, and takes a few seconds. It uses pandas, numpy and matplotlib.
""")

nb = nbf.v4.new_notebook()
nb["cells"] = cells
nb["metadata"] = {"kernelspec": {"display_name": "Python 3", "language": "python", "name": "python3"}, "language_info": {"name": "python"}}
nbf.write(nb, out)
print("wrote", out)
