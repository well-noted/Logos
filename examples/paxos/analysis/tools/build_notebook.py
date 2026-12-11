"""Build analysis/paxos-analysis.ipynb (without outputs); run it with nbrun.py afterwards."""
import pathlib

import nbformat as nbf

out = pathlib.Path(__file__).resolve().parents[1] / "paxos-analysis.ipynb"
cells = []


def md(s):
    cells.append(nbf.v4.new_markdown_cell(s.strip("\n")))


def code(s):
    cells.append(nbf.v4.new_code_cell(s.strip("\n")))


md("""
# Paxos: analysis of the claim runs

## What this notebook does

The model's Info says what Paxos does when messages are lost or late, machines crash, the network is cut, two proposers duel, or acceptors forget. It states eight claims, written down with their pass marks before the runs, each checked over seeds 1 to 20 (plus a repeat check on seeds 1 to 3).

This notebook reads the saved tables of those runs and recomputes every number the Info quotes. It does not run the model. Each section states one finding, computes it, and shows a table or picture. The last section compares each computed number with the one written in the Info.

The majority that every section leans on is

$$q = \\left\\lfloor \\frac{n}{2} \\right\\rfloor + 1,$$

where $q$ is the number of acceptors that make a majority and $n$ is the number of acceptors: 3 of 5, 3 of 4. Any two majorities share at least one acceptor, which is why a chosen value cannot change.
""")

md("""
## Data

All files are in `data/`, one data dictionary (`.dictionary.toml`) beside each. Every row is one run of one seed.

| File | What it is |
|---|---|
| `p1-stress.csv` | Three proposers, 20% of messages lost, 30% delayed, random crashes; 3000 ticks |
| `p2-duel-unlucky.csv` | Two proposers on the unlucky network; 2000 ticks |
| `p3-duel-natural.csv` | Two proposers on an ordinary network; 2000 ticks |
| `p4-leader-unlucky.csv` | Three proposers, a stable leader, the unlucky network; 2000 ticks |
| `p5-no-majority.csv` | One proposer, three of five acceptors down until tick 1000; 1500 ticks |
| `p6-minority-cut.csv` | Two proposers, the minority cut, healed at tick 600; 1200 ticks |
| `p7-amnesia-off.csv`, `p7-amnesia-on.csv` | The amnesia scenario with memory kept and with memory lost; 600 ticks |
| `determinism-p1-1.csv` to `determinism-p6-2.csv` | Seeds 1 to 3 of the P1, P2 and P6 settings, each run twice |

Source: headless BehaviorSpace runs of the model in NetLogo 7.0.4. License: GPL-3.0-or-later, the model's own license. No outside data.
""")

code("""
import csv, re
import numpy as np
import pandas as pd
import matplotlib
import matplotlib.pyplot as plt

BLUE, GREEN, RED = "#2f6db5", "#3a9a3a", "#c0392b"
plt.rcParams.update({"figure.dpi": 100, "axes.spines.top": False, "axes.spines.right": False})

def load(name):
    with open(f"data/{name}.csv", encoding="utf-8", newline="") as f:
        rows = list(csv.reader(f))
    h = next(i for i, r in enumerate(rows) if r and r[0] == "[run number]")
    return [dict(zip(rows[h], r)) for r in rows[h + 1:] if r and r[0].isdigit()]

NUM = ["seed", "decision-tick", "values-chosen", "length chosen-ballots", "learner-mismatches", "max-round",
       "snap-round", "rounds-started", "small-learner-tick", "heal-at", "msgs-sent", "messages-lost"]

def frame(name):
    d = pd.DataFrame(load(name))
    for c in NUM:
        d[c] = pd.to_numeric(d[c])
    d["ballots"] = d["chosen-list"].map(lambda s: re.findall(r"\\[(\\d+)([A-C]) (\\w+) (\\d+)\\]", s))
    d["chosen-values"] = d["ballots"].map(lambda l: sorted({b[2] for b in l}))
    return d.set_index("seed")

sets = ["p1-stress", "p2-duel-unlucky", "p3-duel-natural", "p4-leader-unlucky", "p5-no-majority",
        "p6-minority-cut", "p7-amnesia-off", "p7-amnesia-on"]
T = {n: frame(n) for n in sets}
print({n: len(d) for n, d in T.items()})
""")

md("""
## 1. Never two values, even under heavy faults

**Claim (P1).** Three proposers, no leader, 20% of messages lost, 30% delayed, random crashes (each machine 0.2% per tick, down 50 ticks), 3000 ticks. At most one value was chosen in 20 of 20 seeds, and no learner ever learned a wrong value. The test was not empty: every seed chose a value, and chose it on 14 to 30 different ballots, all carrying the same value.
""")
code("""
p1 = T["p1-stress"]
print("settings in the table:", {c: sorted(set(p1[c])) for c in ["num-proposers", "drop-chance", "delay-chance", "crash-chance", "down-ticks", "stable-leader?"]})
t1 = pd.DataFrame({
    "seeds with at most one value chosen": [(p1["values-chosen"] <= 1).sum()],
    "seeds with no learner mismatch": [(p1["learner-mismatches"] == 0).sum()],
    "seeds where a value was chosen": [(p1["values-chosen"] >= 1).sum()],
    "ballots chosen per seed, min": [p1["length chosen-ballots"].min()],
    "ballots chosen per seed, max": [p1["length chosen-ballots"].max()],
    "seeds where every chosen ballot carried one value": [(p1["chosen-values"].map(len) == 1).sum()],
}).T.rename(columns={0: "of 20 seeds (or count)"})
t1
""")
code("""
fig, ax = plt.subplots(figsize=(6.5, 3.2))
ax.bar(p1.index, p1["length chosen-ballots"], color=BLUE)
ax.set_xlabel("Seed"); ax.set_ylabel("Ballots chosen"); ax.set_xticks([1, 5, 10, 15, 20])
ax.set_title("One value, chosen again and again (3000 ticks)", fontsize=10); ax.grid(axis="y", color="#dddddd")
fig.tight_layout()
""")
md("Under heavy loss, delay and crashes the proposers needed many ballots, but every ballot that got chosen carried the first value: faults cost rounds, never safety.")

md("""
## 2. Why the choice cannot change: a later ballot repeats the value

**Claim (Info, "Why the choice can never change").** Once a value is chosen, any later ballot that is chosen carries the same value, because a promise from a majority brings the accepted value back. The table counts it across the runs of two proposers on an ordinary network, the minority cut, and the amnesia scenario with memory kept: in every seed more than one ballot was chosen, and all carried the first ballot's value.
""")
code("""
rows = []
for name in ["p3-duel-natural", "p6-minority-cut", "p7-amnesia-off"]:
    d = T[name]
    rows.append({"set": name, "seeds": len(d),
                 "seeds with two or more ballots chosen": (d["length chosen-ballots"] >= 2).sum(),
                 "seeds where every chosen ballot carried the first value": (d["chosen-values"].map(len) == 1).sum()})
pd.DataFrame(rows).set_index("set")
""")
md("A late proposer does not change the plan, it repeats it.")

md("""
## 3. The unlucky duel never ends, an ordinary one ends quickly

**Claims (P2, P3).** Two proposers with `unlucky-timing?` on: nothing was chosen in 2000 ticks in 20 of 20 seeds, while the ballots climbed to round 178 to 184. The same without the unlucky network: a value chosen in 20 of 20 seeds, by tick 15 to 52, within 2 to 4 rounds.
""")
code("""
p2, p3, p4 = T["p2-duel-unlucky"], T["p3-duel-natural"], T["p4-leader-unlucky"]
t3 = pd.DataFrame({
    "unlucky network": [(p2["length chosen-ballots"] == 0).sum(), p2["max-round"].min(), p2["max-round"].max(), "none"],
    "ordinary network": [(p3["length chosen-ballots"] == 0).sum(), p3["max-round"].min(), p3["max-round"].max(),
                         f'{p3["decision-tick"].min()} to {p3["decision-tick"].max()}'],
}, index=["seeds with nothing chosen", "highest round, min", "highest round, max", "decision tick"])
t3
""")
md("The unlucky schedule is legal (every message is delivered, just late), so the duel is a case of what FLP says must exist; luck on an ordinary network ends it within a few rounds.")

md("""
## 4. A stable leader decides

**Claim (P4).** Three proposers, a stable leader, the unlucky network: a value chosen by tick 31 at the latest in 20 of 20 seeds, and only the leader ever started a ballot.
""")
code("""
only_a = p4["rounds-started-by"].map(lambda s: s.split()[1:] == ["0", "0]"])
print("seeds decided by tick 31:", ((p4["decision-tick"] >= 0) & (p4["decision-tick"] <= 31)).sum(), "of 20")
print("decision tick:", p4["decision-tick"].min(), "to", p4["decision-tick"].max(), "| median", p4["decision-tick"].median())
print("seeds where only A started a round:", only_a.sum(), "of 20 | highest round:", p4["max-round"].min(), "to", p4["max-round"].max())
""")
code("""
fig, axes = plt.subplots(1, 2, figsize=(8, 3.4))
groups = [("Two proposers,\\nunlucky", p2), ("Two proposers,\\nordinary", p3), ("Leader,\\nunlucky", p4)]
ax = axes[0]
for i, (label, d) in enumerate(groups):
    ticks = d["decision-tick"].where(d["decision-tick"] >= 0, 2000)
    ax.scatter(np.full(len(ticks), i) + np.linspace(-0.2, 0.2, len(ticks)), ticks,
               s=18, color=[RED if t == 2000 else GREEN for t in ticks], alpha=0.85)
ax.set_yscale("log"); ax.set_xticks(range(3), [g[0] for g in groups], fontsize=8)
ax.set_ylabel("Tick of the decision (log scale)"); ax.set_title("When it decided\\n(red = never, plotted at 2000)", fontsize=10)
ax.grid(axis="y", color="#dddddd")
ax = axes[1]
for i, (label, d) in enumerate(groups):
    ax.scatter(np.full(len(d), i) + np.linspace(-0.2, 0.2, len(d)), d["max-round"], s=18, color=BLUE, alpha=0.85)
ax.set_yscale("log"); ax.set_xticks(range(3), [g[0] for g in groups], fontsize=8)
ax.set_ylabel("Highest ballot round (log scale)"); ax.set_title("How high the ballots climbed", fontsize=10)
ax.grid(axis="y", color="#dddddd")
fig.text(0.5, 0.01, "20 seeds each; a dot is one seed", ha="center", fontsize=8, color="#555555")
fig.tight_layout(rect=(0, 0.04, 1, 1))
""")
md("With no rival, the unlucky network has nothing to hold: the leader decides in one round, in every seed.")

md("""
## 5. No majority, no decision; a majority back, a decision

**Claim (P5).** Three of five acceptors down: nothing chosen in 1000 ticks in 20 of 20 seeds, although the proposer kept trying (17 ballots). With one acceptor back at tick 1000, a value was chosen by tick 1078, in 20 of 20.
""")
code("""
p5 = T["p5-no-majority"]
print("seeds with nothing chosen before tick 1000:", (p5["decision-tick"] >= 1000).sum(), "of 20")
print("highest round at tick 1000:", sorted(set(p5["snap-round"])))
print("decision tick:", p5["decision-tick"].min(), "to", p5["decision-tick"].max(), "| median", p5["decision-tick"].median())
print("seeds decided by tick 1078:", ((p5["decision-tick"] >= 1000) & (p5["decision-tick"] <= 1078)).sum(), "of 20")
""")
md("A majority of five is three. With three acceptors down only two can answer, so the proposer waits out its timeout and tries a higher ballot again and again. Once the third acceptor is back, the next ballot can finish.")

md("""
## 6. The minority waits, then adopts the majority's value

**Claim (P6).** In the minority cut, B's side (two of five acceptors) chose nothing before the heal, A's side chose tacos, pho was never chosen, and the learner on B's side learned tacos 30 to 47 ticks after the heal, in 20 of 20 seeds on each count.
""")
code("""
p6 = T["p6-minority-cut"]
HEAL = int(p6["heal-at"].iloc[0])
after = p6["small-learner-tick"] - HEAL
t6 = pd.DataFrame({
    "seeds (of 20)": [
        (p6["b-chosen-before-heal?"] == "false").sum(),
        (p6["a-value-chosen-before-heal?"] == "true").sum(),
        (p6["b-value-chosen?"] == "false").sum(),
        (p6["small-learner-learned"] == "tacos").sum(),
    ]}, index=["B's side chose nothing before the heal", "A's value chosen before the heal",
               "B's own value (pho) never chosen", "far-side learner learned tacos"])
print("heal at tick", HEAL, "| learner learned", int(after.min()), "to", int(after.max()), "ticks after the heal (median", after.median(), ")")
t6
""")
code("""
fig, ax = plt.subplots(figsize=(6.5, 3.2))
ax.hist(after, bins=range(int(after.min()) - 1, int(after.max()) + 3, 2), color=BLUE, edgecolor="white")
ax.set_xlabel(f"Ticks from the heal (tick {HEAL}) until the far-side learner knows"); ax.set_ylabel("Seeds")
fig.tight_layout()
""")
md("The cut-off side never guesses. After the heal, B's next ballot reaches a majority, its promises bring tacos back, and it proposes tacos: the CP choice of the CAP model, carried out by Paxos.")

md("""
## 7. Memory matters

**Claim (P7).** In the amnesia scenario, with the real storage rule (acceptors keep their ledgers) tacos is chosen twice and no other value; with `acceptors-forget?` on, two values are chosen: 20 of 20 seeds each.
""")
code("""
off, on = T["p7-amnesia-off"], T["p7-amnesia-on"]
t7 = pd.DataFrame({
    "memory kept": [(off["values-chosen"] == 1).sum(), (off["length chosen-ballots"] == 2).sum(), (off["chosen-values"].map(tuple) == ("tacos",)).sum()],
    "acceptors forget": [(on["values-chosen"] == 2).sum(), (on["length chosen-ballots"] == 2).sum(), (on["chosen-values"].map(tuple) == ("pho", "tacos")).sum()],
}, index=["seeds with the expected number of values (1 / 2)", "seeds with two ballots chosen", "seeds with the expected values (tacos / pho and tacos)"])
print("chosen ballots, seed 1:", off["chosen-list"].iloc[0], "|", on["chosen-list"].iloc[0])
t7
""")
md("Without a ledger, the acceptors that held tacos cannot tell proposer B that it was already accepted, so B is free to propose pho. This is the rule the model breaks on purpose.")

md("""
## 8. The same seed gives the same run

**Claim (P8).** Two runs of seeds 1 to 3 of the P1, P2 and P6 sets were identical in every column, including each machine's final state and the random-number generator's state.
""")
code("""
det = []
for k in ["p1", "p2", "p6"]:
    d1, d2 = load(f"determinism-{k}-1"), load(f"determinism-{k}-2")
    for a, b in zip(d1, d2):
        det.append({"set": k.upper(), "seed": a["seed"], "identical": a == b, "columns compared": len(a) - 2})
det = pd.DataFrame(det)
print("runs:", len(det), "| identical:", det["identical"].sum())
det
""")

md("## Check against the Info")
code("""
checks = []
def check(label, info, got, ok):
    checks.append((label, info, got, "OK" if ok else "DIFFERS"))

def span(s):
    return f"{int(s.min())} to {int(s.max())}"

check("P1 at most one value, seeds", "20 of 20", f'{(p1["values-chosen"] <= 1).sum()}', (p1["values-chosen"] <= 1).all())
check("P1 no wrong value learned, seeds", "20 of 20", f'{(p1["learner-mismatches"] == 0).sum()}', (p1["learner-mismatches"] == 0).all())
check("P1 a value chosen in every seed", "20 of 20", f'{(p1["values-chosen"] >= 1).sum()}', (p1["values-chosen"] >= 1).all())
check("P1 ballots chosen per seed", "14 to 30", span(p1["length chosen-ballots"]),
      (p1["length chosen-ballots"].min(), p1["length chosen-ballots"].max()) == (14, 30))
check("P1 all ballots carry one value, seeds", "20 of 20", f'{(p1["chosen-values"].map(len) == 1).sum()}', (p1["chosen-values"].map(len) == 1).all())
got = (p1["drop-chance"].iloc[0], p1["delay-chance"].iloc[0], p1["crash-chance"].iloc[0], p1["down-ticks"].iloc[0])
check("P1 settings (drop, delay, crash, down)", "0.2, 0.3, 0.002, 50", ", ".join(got), got == ("0.2", "0.3", "0.002", "50"))
check("P2 nothing chosen, seeds", "20 of 20", f'{(p2["length chosen-ballots"] == 0).sum()}', (p2["length chosen-ballots"] == 0).all())
check("P2 highest round", "178 to 184", span(p2["max-round"]), (p2["max-round"].min(), p2["max-round"].max()) == (178, 184))
check("P3 a value chosen, seeds", "20 of 20", f'{(p3["decision-tick"] >= 0).sum()}', (p3["decision-tick"] >= 0).all())
check("P3 decision tick", "15 to 52", span(p3["decision-tick"]), (p3["decision-tick"].min(), p3["decision-tick"].max()) == (15, 52))
check("P3 highest round", "2 to 4", span(p3["max-round"]), (p3["max-round"].min(), p3["max-round"].max()) == (2, 4))
ok4 = (p4["decision-tick"] >= 0) & (p4["decision-tick"] <= 31)
check("P4 decided by tick 31, seeds", "20 of 20", f"{ok4.sum()}", ok4.all())
check("P4 decision tick, latest", "31", f'{p4["decision-tick"].max()}', p4["decision-tick"].max() == 31)
check("P4 only the leader started a ballot, seeds", "20 of 20", f"{only_a.sum()}", only_a.all())
check("P5 nothing chosen before tick 1000, seeds", "20 of 20", f'{(p5["decision-tick"] >= 1000).sum()}', (p5["decision-tick"] >= 1000).all())
check("P5 ballots tried by tick 1000", "17", ", ".join(map(str, sorted(set(p5["snap-round"])))), set(p5["snap-round"]) == {17})
ok5 = (p5["decision-tick"] >= 1000) & (p5["decision-tick"] <= 1078)
check("P5 chosen by tick 1078, seeds", "20 of 20", f"{ok5.sum()}", ok5.all())
check("P6 B's side chose nothing before heal", "20 of 20", f'{(p6["b-chosen-before-heal?"] == "false").sum()}', (p6["b-chosen-before-heal?"] == "false").all())
check("P6 A's side chose tacos", "20 of 20", f'{(p6["a-value-chosen-before-heal?"] == "true").sum()}', (p6["a-value-chosen-before-heal?"] == "true").all())
check("P6 pho never chosen", "20 of 20", f'{(p6["b-value-chosen?"] == "false").sum()}', (p6["b-value-chosen?"] == "false").all())
check("P6 far learner learned tacos, seeds", "20 of 20", f'{(p6["small-learner-learned"] == "tacos").sum()}', (p6["small-learner-learned"] == "tacos").all())
check("P6 learner delay after the heal (ticks)", "30 to 47", span(after), (after.min(), after.max()) == (30, 47))
check("P7 memory kept: one value, seeds", "20 of 20", f'{(off["values-chosen"] == 1).sum()}', (off["values-chosen"] == 1).all())
ok7 = (off["length chosen-ballots"] == 2) & (off["chosen-values"].map(tuple) == ("tacos",))
check("P7 memory kept: tacos chosen twice, seeds", "20 of 20", f"{ok7.sum()}", ok7.all())
check("P7 acceptors forget: two values, seeds", "20 of 20", f'{(on["values-chosen"] == 2).sum()}', (on["values-chosen"] == 2).all())
check("P8 identical repeats", "9 of 9", f'{det["identical"].sum()} of {len(det)}', len(det) == 9 and det["identical"].all())
res = pd.DataFrame(checks, columns=["Number", "Info says", "Computed", "Result"])
print(res["Result"].value_counts().to_dict())
res
""")

md("""
## Limits

- **Pictures at one moment are not reproduced.** The Info's animations and stills (one round, the duel, the leader, the amnesia split, the cut and the heal, the whole screen) come from single seed-1 runs of the model with the view exported. The saved tables hold final counts and the list of chosen ballots, not a tick-by-tick history, so no ballot staircase is drawn here.
- **Stories are not data.** The step-by-step account of the amnesia scenario (acceptors 1 to 3 choose tacos, then 1 and 2 forget) is the scripted scenario; the tables confirm its outcome, one value or two, not the steps. The majority arithmetic (3 of 5, 3 of 4) is the formula above, not a table.
- **One configuration per claim.** Each set uses five acceptors and the settings in its dictionary. The Info's "Things to try" (four acceptors, a 2-2 cut, a retry timeout shorter than a round trip) are explorations, not recorded claims.
- **A demonstration, not a proof.** Twenty seeds show the behavior the algorithm is proved to have; they do not prove it for every schedule. The FLP result is cited, not computed.
""")

md("""
## How to run it

Run the cells from top to bottom. It reads only the files in `data/`, needs no network, and takes a few seconds. It uses pandas, numpy and matplotlib.
""")

nb = nbf.v4.new_notebook()
nb["cells"] = cells
nb["metadata"] = {"kernelspec": {"display_name": "Python 3", "language": "python", "name": "python3"}, "language_info": {"name": "python"}}
nbf.write(nb, out)
print("wrote", out)
