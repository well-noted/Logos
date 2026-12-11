"""Build analysis/raft-analysis.ipynb (without outputs); run it with nbrun.py afterwards."""
import pathlib

import nbformat as nbf

out = pathlib.Path(__file__).resolve().parents[1] / "raft-analysis.ipynb"
cells = []


def md(s):
    cells.append(nbf.v4.new_markdown_cell(s.strip("\n")))


def code(s):
    cells.append(nbf.v4.new_code_cell(s.strip("\n")))


md("""
# Raft: analysis of the claim runs

## What this notebook does

The model's Info says what happens to a group of phones that keep one numbered list of plans under Raft: they stay safe under lost, late and crashed messages, they split votes forever with fixed timeouts and not with random ones, a leader cut off from the majority never commits, and two broken-on-purpose rules (the commit rule and the election restriction) break safety every time. The Info states these as claims written down, with pass marks, before the runs, each checked over seeds 1 to 20.

This notebook reads the saved tables of those runs and recomputes every number the Info quotes in its section "What the model shows, in numbers". It does not run the model. Each section states one finding, computes it, and shows a table or picture. The last section compares each computed number with the one written in the Info.

The paper behind the model is Ongaro and Ousterhout (2014), "In search of an understandable consensus algorithm"; its five safety properties (Figure 3) are what the model's referee counts.
""")

md("""
## Data

All files are in `data/`, one data dictionary (`.dictionary.toml`) beside each. Every table has one row per run (seed) and the same columns.

| File | What it is |
|---|---|
| `r1-stress.csv` | Stress: 20% of messages lost, 30% delayed, random crashes at 0.05% per phone per tick, 5000 ticks |
| `r1b-heavy.csv` | The same with crashes at 0.2% |
| `r1c-leader.csv` | The first stress set plus crashes aimed at the leader in the middle of sending a plan (`leader-crash-chance` 0.1) |
| `r4a-fixed.csv`, `r4b-random.csv`, `r4c-narrow.csv` | Leader crash scenario with fixed timeouts, random timeouts of 100 to 200 ticks, and a narrow range of 100 to 105 |
| `r5-minority.csv` | Minority leader scenario (cut at tick 400, healed at 1000) |
| `r6-fig8-kept.csv`, `r6-fig8-broken.csv`, `r6-fig8e-kept.csv` | Figure 8 with the commit rule, with `count-old-terms?` on, and the panel (e) variant |
| `r7-stale-kept.csv`, `r7-stale-broken.csv` | Stale candidate with the election restriction, and with `vote-for-any-log?` on |
| `determinism-r1-1.csv` and `-2`, `determinism-r5-1.csv` and `-2`, `determinism-r6-1.csv` and `-2` | Two repeats of seeds 1 to 3 of three of the sets |

Source: headless BehaviorSpace runs of the model in NetLogo 7.0.4. License: GPL-3.0-or-later, the model's own license. No outside data.
""")

code("""
import csv
import numpy as np
import pandas as pd
import matplotlib
import matplotlib.pyplot as plt

KEPT, BROKEN, GREY = "#2e8b57", "#c0392b", "#7f8c8d"
plt.rcParams.update({"figure.dpi": 100, "axes.spines.top": False, "axes.spines.right": False, "font.size": 9})

def load(name, as_text=False):
    with open(f"data/{name}.csv", encoding="utf-8", newline="") as f:
        rows = list(csv.reader(f))
    h = next(i for i, r in enumerate(rows) if r and r[0] == "[run number]")
    d = pd.DataFrame(rows[h + 1:], columns=rows[h])
    if as_text:
        return d
    return d.apply(lambda c: c.map(_cell))

def _cell(v):
    if v in ("true", "false"):
        return v == "true"
    try:
        return int(v)
    except ValueError:
        try:
            return float(v)
        except ValueError:
            return v

names = ["r1-stress", "r1b-heavy", "r1c-leader", "r4a-fixed", "r4b-random", "r4c-narrow", "r5-minority",
         "r6-fig8-kept", "r6-fig8-broken", "r6-fig8e-kept", "r7-stale-kept", "r7-stale-broken"]
R = {n: load(n).set_index("seed") for n in names}
print({n: len(d) for n, d in R.items()})
SAFETY = ["max-leaders-in-term", "lm-violations", "lao-violations", "lc-violations", "commit-conflicts", "applied-conflicts"]

def rng(s):
    return f"{s.min():g} to {s.max():g}"

def count(mask):
    return int(mask.sum())
""")

md("""
## 1. Safety under stress

**Claim.** Under 20% of messages lost, 30% delayed and random crashes, for 5000 ticks, every one of the paper's five properties held in 20 of 20 seeds, at two crash rates (0.05% and 0.2% per phone per tick). Plans kept being committed throughout: 81 to 121 per run at the lower rate.

The model's referee counts a violation of each property: more than one leader in a term, two lists that disagree where they should match (log matching), a leader's list losing an entry (leader append-only), a leader missing a committed plan (leader completeness), and two different plans settled at one index (state machine safety, counted when a plan is committed and again when it is carried out).
""")
code("""
rows = []
for n, label in [("r1-stress", "Crashes 0.05%"), ("r1b-heavy", "Crashes 0.2%"), ("r1c-leader", "0.05% plus leader crashes")]:
    d = R[n]
    clean = (d["max-leaders-in-term"] <= 1) & (d[SAFETY[1:]].sum(axis=1) == 0)
    rows.append({"Set": label, "Seeds with all five properties held": f"{count(clean)} of {len(d)}",
                 "Committed plans per run": rng(d["committed-count"]), "Median committed": d["committed-count"].median(),
                 "Messages lost per run": rng(d["messages-lost"])})
pd.DataFrame(rows).set_index("Set")
""")
md("In all three sets every safety count is zero in every seed, while hundreds of messages are lost and phones crash and restart. The model's own referee never raised an alarm.")

md("""
## 2. Some stress tests were milder than planned

**Claim.** Each claim also said how much should happen, so that a pass would mean something. At the lower crash rate the leader crashed less often than expected: fewer than 5 terms with a leader in 16 of the 20 seeds, and fewer than 3 changes of leader in 11. At the higher rate, 3 seeds still had fewer than 5 terms with a leader. At either rate, a follower's uncommitted entry was seldom overwritten (in 5 of 40 runs). Those marks were not met.
""")
code("""
lo, hi = R["r1-stress"], R["r1b-heavy"]
c2 = pd.DataFrame({
    "Seeds with fewer than 5 terms with a leader": [count(lo["terms-with-leader"] < 5), count(hi["terms-with-leader"] < 5)],
    "Seeds with fewer than 3 changes of leader": [count(lo["leader-changes"] < 3), count(hi["leader-changes"] < 3)],
    "Runs with an uncommitted entry overwritten": [count(lo["overwritten"] > 0), count(hi["overwritten"] > 0)],
}, index=["Crashes 0.05%", "Crashes 0.2%"])
c2["Runs with an uncommitted entry overwritten, both sets"] = [count(lo["overwritten"] > 0) + count(hi["overwritten"] > 0), ""]
c2
""")
md("Random crashes rarely hit the leader, so few new leaders were needed, and a follower seldom held an entry the next leader lacked. This is why the next set aims crashes at the leader.")

md("""
## 3. Crashes aimed at the leader

**Claim.** A further test crashed the leader in the middle of sending a plan (`leader-crash-chance` 0.1), on top of the same lost and late messages and random crashes. In 20 of 20 seeds: 6 to 12 such crashes per run, 7 to 15 terms with a leader, uncommitted entries overwritten in every run (2 to 8 each time), and the five properties held throughout.
""")
code("""
d = R["r1c-leader"]
pd.DataFrame({
    "Leader crashes per run": [rng(d["leader-crashes"])],
    "Terms with a leader": [rng(d["terms-with-leader"])],
    "Seeds with an overwrite": [f'{count(d["overwritten"] > 0)} of 20'],
    "Entries overwritten per run": [rng(d["overwritten"])],
    "Seeds with all five properties held": [f'{count((d["max-leaders-in-term"] <= 1) & (d[SAFETY[1:]].sum(axis=1) == 0))} of 20'],
}, index=["Result"]).T
""")
code("""
fig, axes = plt.subplots(1, 3, figsize=(7.2, 3.0), sharey=False)
for ax, col, ttl in zip(axes, ["terms-with-leader", "leader-changes", "overwritten"],
                        ["Terms with a leader", "Leader changes after the first commit", "Entries overwritten"]):
    for i, (n, lab) in enumerate([("r1-stress", "0.05%"), ("r1b-heavy", "0.2%"), ("r1c-leader", "leader\\ncrashes")]):
        y = R[n][col].values
        x = i + np.linspace(-0.25, 0.25, len(y))
        ax.scatter(x, y, s=14, color=[GREY, GREY, KEPT][i], alpha=0.8)
        ax.hlines(np.median(y), i - 0.3, i + 0.3, color="black", lw=1.5)
    ax.set_xticks([0, 1, 2]); ax.set_xticklabels(["0.05%", "0.2%", "leader\\ncrashes"])
    ax.set_title(ttl, fontsize=8); ax.grid(axis="y", color="#dddddd")
axes[0].set_ylabel("Per run (one dot per seed; line = median)")
fig.tight_layout()
""")
md("Aiming crashes at the leader raises all three counts well above the plain random crashes, and the referee still finds nothing wrong.")

md("""
## 4. Fixed timeouts split forever

**Claim.** After the leader's crash, four phones with the same timeout split every vote for 2000 ticks, in 20 of 20 seeds: 19 split votes in a row.
""")
code("""
a = R["r4a-fixed"]
no_new = (a["new-leader-tick"] == -1)
pd.DataFrame({
    "Seeds with no new leader to the end of the run": [f"{count(no_new)} of 20"],
    "Run length (ticks)": [int(a["[step]"].iloc[0])],
    "Leader crashed at tick": [rng(a["crash-tick"])],
    "Ticks left after the crash": [int(a["[step]"].iloc[0] - a["crash-tick"].max())],
    "Split votes (terms with no leader)": [rng(a["split-terms"])],
    "Term at the end": [rng(a["highest-term"])],
}, index=["Result"]).T
""")
md("Every seed behaves the same: with equal timeouts nothing random is left, so the four phones stand at the same moment and the votes split. No new leader appears in the roughly 2000 ticks after the crash, and the term climbs from 1 to 21.")

md("""
## 5. Random timeouts do not

**Claim.** With timeouts drawn from 100 to 200 ticks, a new leader came 112 to 257 ticks after the crash, in 20 of 20 seeds, with at most one split vote. With a narrow range (100 to 105), it took 113 to 1237 ticks and up to 17 split votes.
""")
code("""
b, c = R["r4b-random"], R["r4c-narrow"]
pd.DataFrame({
    "Seeds with a new leader": [f'{count(b["downtime"] >= 0)} of 20', f'{count(c["downtime"] >= 0)} of 20'],
    "Ticks from crash to new leader": [rng(b["downtime"]), rng(c["downtime"])],
    "Median ticks": [b["downtime"].median(), c["downtime"].median()],
    "Split votes": [rng(b["split-terms"]), rng(c["split-terms"])],
}, index=["Random 100 to 200", "Narrow 100 to 105"])
""")
code("""
fig, axes = plt.subplots(1, 2, figsize=(7.2, 3.2))
sets = [("r4a-fixed", "fixed"), ("r4b-random", "100 to 200"), ("r4c-narrow", "100 to 105")]
ax = axes[0]
for i, (n, lab) in enumerate(sets):
    d = R[n]
    x = i + np.linspace(-0.25, 0.25, len(d))
    if n == "r4a-fixed":
        ax.scatter(x, np.full(len(d), 2000), marker="x", s=18, color=BROKEN)
    else:
        ax.scatter(x, d["downtime"], s=14, color=KEPT if n == "r4b-random" else GREY, alpha=0.8)
ax.set_yscale("log"); ax.set_xticks(range(3)); ax.set_xticklabels([s[1] for s in sets])
ax.set_ylabel("Ticks until a new leader (log scale)"); ax.set_xlabel("Election timeouts (ticks)")
ax.text(0, 2600, "none in 2000", ha="center", fontsize=7, color=BROKEN); ax.set_ylim(80, 4000)
ax.grid(axis="y", color="#dddddd")
ax = axes[1]
for i, (n, lab) in enumerate(sets):
    d = R[n]
    ax.scatter(i + np.linspace(-0.25, 0.25, len(d)), d["split-terms"], s=14, color=[BROKEN, KEPT, GREY][i], alpha=0.8)
ax.set_xticks(range(3)); ax.set_xticklabels([s[1] for s in sets]); ax.set_xlabel("Election timeouts (ticks)")
ax.set_ylabel("Split votes before a leader"); ax.grid(axis="y", color="#dddddd")
fig.tight_layout()
""")
md("A wide random range elects a leader within a few hundred ticks, almost never splitting; a narrow one still always succeeds but sometimes needs many tries; no randomness never succeeds.")

md("""
## 6. The minority never commits

**Claim.** In the minority leader scenario the old leader's 15 plans during the cut were never committed, the other side elected a new leader and committed 8 to 12 plans, two leaders held the role at once, and every list agreed within 48 ticks of the heal: 20 of 20 on each count.
""")
code("""
m = R["r5-minority"]
heal = int(m["heal-at"].iloc[0])
m = m.assign(new_side_commits=m["heal-committed"] - m["cut-committed"], ticks_to_agree=m["converge-tick"] - heal)
pd.DataFrame({
    "Plans handed to the old leader during the cut": [rng(m["length minority-plans"])],
    "Seeds where any of them was committed": [f'{count(m["minority-committed?"])} of 20'],
    "Old leader's commit index, cut to heal": [f'{count(m["old-ci-cut"] == m["old-ci-heal"])} of 20 unchanged'],
    "Plans committed by the other side during the cut": [rng(m["new_side_commits"])],
    "Seeds with two leaders at once": [f'{count(m["two-leaders?"])} of 20'],
    "Ticks after the heal until every list agreed": [rng(m["ticks_to_agree"])],
    "Entries overwritten": [rng(m["overwritten"])],
    "Seeds with all safety counts zero": [f'{count((m["max-leaders-in-term"] <= 1) & (m[SAFETY[1:]].sum(axis=1) == 0))} of 20'],
}, index=["Result"]).T
""")
code("""
fig, ax = plt.subplots(figsize=(7.0, 3.0))
s = m.index.values
ax.bar(s - 0.2, m["old-ci-heal"], 0.4, color=BROKEN, label="Old leader (cut off): commit index at the heal")
ax.bar(s + 0.2, m["new_side_commits"], 0.4, color=KEPT, label="Majority side: plans committed during the cut")
ax.set_xlabel("Seed"); ax.set_ylabel("Plans"); ax.set_xticks(s[::2])
ax.legend(fontsize=7, frameon=False, loc="upper left", bbox_to_anchor=(0, 1.22), ncol=1)
fig.tight_layout()
""")
md("The cut-off leader's commit index stays where it was at the cut, while the majority side, with a new leader of a higher term, commits 8 to 12 plans. After the heal the old leader steps down and its dead plans are overwritten.")

md("""
## 7. Figure 8

**Claim.** With the rule, the term-2 plan reached a majority and was still replaced, and nothing committed was ever lost, in 20 of 20. With `count-old-terms?` on, two plans were settled at one index in 20 of 20. In panel (e), S5 never won, in 20 of 20.
""")
code("""
k, br, e = R["r6-fig8-kept"], R["r6-fig8-broken"], R["r6-fig8e-kept"]
c7 = pd.DataFrame({
    "Term-2 plan reached a majority": [count(k["x-majority-tick"] >= 0), count(br["x-majority-tick"] >= 0), count(e["x-majority-tick"] >= 0)],
    "Then lost from the majority": [count(k["x-lost-tick"] >= 0), count(br["x-lost-tick"] >= 0), count(e["x-lost-tick"] >= 0)],
    "Seeds with applied conflicts": [count(k["applied-conflicts"] > 0), count(br["applied-conflicts"] > 0), count(e["applied-conflicts"] > 0)],
    "Applied conflicts per run": [rng(k["applied-conflicts"]), rng(br["applied-conflicts"]), rng(e["applied-conflicts"])],
    "Seeds with a completeness violation": [count(k["lc-violations"] > 0), count(br["lc-violations"] > 0), count(e["lc-violations"] > 0)],
    "S5 won after S1's crash": [count(k["late-s5-led?"]), count(br["late-s5-led?"]), count(e["late-s5-led?"])],
    "Term-2 plan committed and everywhere at the end": [count(k["x-committed-everywhere?"]), count(br["x-committed-everywhere?"]), count(e["x-committed-everywhere?"])],
}, index=["Figure 8, rule kept", "Figure 8, rule broken", "Figure 8 (e), rule kept"]).T
c7
""")
code("""
fig, ax = plt.subplots(figsize=(7.0, 3.0))
ax.scatter(k.index, k["x-majority-tick"], color=KEPT, s=18, label="term-2 plan first on a majority")
ax.scatter(k.index, k["x-lost-tick"], color=BROKEN, s=18, marker="v", label="then lost from the majority")
for s, a, b in zip(k.index, k["x-majority-tick"], k["x-lost-tick"]):
    ax.plot([s, s], [a, b], color="#bbbbbb", lw=1, zorder=0)
ax.set_xlabel("Seed"); ax.set_ylabel("Tick (rule kept)"); ax.set_xticks(k.index[::2])
ax.legend(fontsize=7, frameon=False, loc="upper left", bbox_to_anchor=(0, 1.2), ncol=2)
fig.tight_layout()
""")
md("In every seed the term-2 plan was on three of five lists and was then replaced, as in the paper's panels (c) and (d); with the rule kept this loses nothing committed. With the rule broken, the term-4 leader counts three copies of the term-2 plan and commits it, the term-5 leader's term-3 plan is then committed at the same index, and the referee records the clash.")

md("""
## 8. The election restriction

**Claim.** The stale phone never led with the rule, and always led and overwrote committed plans without it: 20 of 20 each.
""")
code("""
sk, sb = R["r7-stale-kept"], R["r7-stale-broken"]
pd.DataFrame({
    "Stale phone led": [count(sk["stale-led?"]), count(sb["stale-led?"])],
    "Seeds with a completeness violation": [count(sk["lc-violations"] > 0), count(sb["lc-violations"] > 0)],
    "Applied conflicts per run": [rng(sk["applied-conflicts"]), rng(sb["applied-conflicts"])],
    "Entries overwritten per run": [rng(sk["overwritten"]), rng(sb["overwritten"])],
    "Seeds with a new leader after the heal": [count(sk["after-heal-leader?"]), count(sb["after-heal-leader?"])],
    "Seeds with all safety counts zero": [count((sk["max-leaders-in-term"] <= 1) & (sk[SAFETY[1:]].sum(axis=1) == 0)),
                                           count((sb["max-leaders-in-term"] <= 1) & (sb[SAFETY[1:]].sum(axis=1) == 0))],
}, index=["Restriction kept", "Restriction broken"]).T
""")
md("The phone that was cut off alone comes back with a high term and asks for votes. With the restriction the others refuse, since its list is behind; without it they vote for it, it leads, and it overwrites plans the group had already committed.")

md("""
## 9. The same seed gives the same run

**Claim.** Two runs of the same seed gave identical results, down to every phone's list and the random-number generator's state.
""")
code("""
rows = []
for n in ["determinism-r1", "determinism-r5", "determinism-r6"]:
    x, y = load(n + "-1", as_text=True), load(n + "-2", as_text=True)
    same = [bool((x.iloc[i] == y.iloc[i]).all()) for i in range(len(x))]
    rows.append({"Set": n, "Runs": len(x), "Identical in every column": sum(same), "Columns compared": x.shape[1],
                 "Includes every phone's list and the generator probe": all(c in x.columns for c in ["server-states", "rng-probe"])})
det = pd.DataFrame(rows).set_index("Set")
det
""")

md("""
## 10. The stress runs raised no alarm

**Remark in the Info ("Things to try").** In the model's stress runs, 60 runs in all, no `safety alarms` ever rose without a broken-on-purpose switch.
""")
code("""
stress = pd.concat([R["r1-stress"], R["r1b-heavy"], R["r1c-leader"]])
alarms = stress[SAFETY[1:]].sum(axis=1) + (stress["max-leaders-in-term"] > 1)
print(len(stress), "runs; runs with any alarm:", count(alarms > 0))
""")

md("## Check against the Info")
code("""
checks = []
def check(label, info, got, ok):
    checks.append((label, info, got, "OK" if ok else "DIFFERS"))

def clean(d):
    return (d["max-leaders-in-term"] <= 1) & (d[SAFETY[1:]].sum(axis=1) == 0)

r1, r1b, r1c = R["r1-stress"], R["r1b-heavy"], R["r1c-leader"]
check("Safety, crashes 0.05%", "20 of 20", count(clean(r1)), count(clean(r1)) == 20)
check("Safety, crashes 0.2%", "20 of 20", count(clean(r1b)), count(clean(r1b)) == 20)
check("Committed plans, lower rate", "81 to 121", rng(r1["committed-count"]), (r1["committed-count"].min(), r1["committed-count"].max()) == (81, 121))
check("Seeds < 5 terms with a leader, lower rate", "16 of 20", count(r1["terms-with-leader"] < 5), count(r1["terms-with-leader"] < 5) == 16)
check("Seeds < 3 leader changes, lower rate", "11", count(r1["leader-changes"] < 3), count(r1["leader-changes"] < 3) == 11)
check("Seeds < 5 terms with a leader, higher rate", "3", count(r1b["terms-with-leader"] < 5), count(r1b["terms-with-leader"] < 5) == 3)
ow = count(r1["overwritten"] > 0) + count(r1b["overwritten"] > 0)
check("Runs with an overwrite, both rates", "5 of 40", ow, ow == 5)
check("Leader-crash set: safety", "20 of 20", count(clean(r1c)), count(clean(r1c)) == 20)
check("Leader-crash set: crashes per run", "6 to 12", rng(r1c["leader-crashes"]), (r1c["leader-crashes"].min(), r1c["leader-crashes"].max()) == (6, 12))
check("Leader-crash set: terms with a leader", "7 to 15", rng(r1c["terms-with-leader"]), (r1c["terms-with-leader"].min(), r1c["terms-with-leader"].max()) == (7, 15))
check("Leader-crash set: seeds with an overwrite", "20 of 20", count(r1c["overwritten"] > 0), count(r1c["overwritten"] > 0) == 20)
check("Leader-crash set: entries overwritten", "2 to 8", rng(r1c["overwritten"]), (r1c["overwritten"].min(), r1c["overwritten"].max()) == (2, 8))
a, b, c = R["r4a-fixed"], R["r4b-random"], R["r4c-narrow"]
check("Fixed timeouts: no new leader", "20 of 20", count(a["new-leader-tick"] == -1), count(a["new-leader-tick"] == -1) == 20)
check("Fixed timeouts: ticks after the crash", "2000", int(a["[step]"].iloc[0] - a["crash-tick"].max()), (a["[step]"].iloc[0] - a["crash-tick"].max()) >= 2000)
check("Fixed timeouts: split votes in a row", "19", rng(a["split-terms"]), a["split-terms"].eq(19).all())
check("Random timeouts: new leader in", "20 of 20", count(b["downtime"] >= 0), count(b["downtime"] >= 0) == 20)
check("Random timeouts: ticks after the crash", "112 to 257", rng(b["downtime"]), (b["downtime"].min(), b["downtime"].max()) == (112, 257))
check("Random timeouts: split votes", "at most 1", b["split-terms"].max(), b["split-terms"].max() <= 1)
check("Narrow range: ticks after the crash", "113 to 1237", rng(c["downtime"]), (c["downtime"].min(), c["downtime"].max()) == (113, 1237))
check("Narrow range: most split votes", "17", c["split-terms"].max(), c["split-terms"].max() == 17)
check("Minority: plans handed to old leader", "15", rng(m["length minority-plans"]), m["length minority-plans"].eq(15).all())
check("Minority: none committed", "20 of 20", count(~m["minority-committed?"]), (~m["minority-committed?"]).all())
check("Minority: old leader's commit index unchanged", "20 of 20", count(m["old-ci-cut"] == m["old-ci-heal"]), (m["old-ci-cut"] == m["old-ci-heal"]).all())
check("Minority: new side commits during the cut", "8 to 12", rng(m["new_side_commits"]), (m["new_side_commits"].min(), m["new_side_commits"].max()) == (8, 12))
check("Minority: two leaders at once", "20 of 20", count(m["two-leaders?"]), m["two-leaders?"].all())
check("Minority: ticks after the heal until agreement", "within 48", m["ticks_to_agree"].max(), m["ticks_to_agree"].max() <= 48 and (m["ticks_to_agree"] > 0).all())
check("Figure 8, rule: plan on a majority, then replaced", "20 of 20", count((k["x-majority-tick"] >= 0) & (k["x-lost-tick"] > k["x-majority-tick"])), ((k["x-majority-tick"] >= 0) & (k["x-lost-tick"] > k["x-majority-tick"])).all())
check("Figure 8, rule: nothing committed lost", "20 of 20", count(clean(k)), clean(k).all())
check("Figure 8, rule broken: two plans at one index", "20 of 20", count(br["applied-conflicts"] > 0), (br["applied-conflicts"] > 0).all())
check("Panel (e): S5 never won", "20 of 20", count(~e["late-s5-led?"]), (~e["late-s5-led?"]).all())
check("Restriction kept: stale phone never led", "20 of 20", count(~sk["stale-led?"]), (~sk["stale-led?"]).all())
check("Restriction broken: stale phone led", "20 of 20", count(sb["stale-led?"]), sb["stale-led?"].all())
check("Restriction broken: committed plans overwritten", "20 of 20", count((sb["lc-violations"] > 0) & (sb["applied-conflicts"] > 0)), ((sb["lc-violations"] > 0) & (sb["applied-conflicts"] > 0)).all())
check("Same seed, same run", "all identical", f'{int(det["Identical in every column"].sum())} of {int(det["Runs"].sum())}', det["Identical in every column"].sum() == det["Runs"].sum())
check("Stress runs with an alarm", "none of 60", f"{count(alarms > 0)} of {len(stress)}", len(stress) == 60 and count(alarms > 0) == 0)
res = pd.DataFrame(checks, columns=["Number", "Info says", "Computed", "Result"])
print(res["Result"].value_counts().to_dict())
res
""")

md("""
## Limits

- **Pictures at one moment are not reproduced.** The Info's pictures and animations (the election, the split vote, Figure 8, the stale phone) come from single seed-1 runs with frame exports. The saved tables hold only end-of-run summaries and event ticks, so no curve over time is drawn here; a picture would need a run.
- **Summaries, not histories.** The tables record counts and the tick of a few events per run, not every phone's list at every tick (apart from each run's final state).
- **One set of settings per claim.** The runs use the defaults (5 phones, link delay 5, heartbeat 50) except where a set names a change. The Info's "Things to try" (seven phones, other cuts, a heartbeat longer than the timeout) are explorations, not recorded claims.
- **Safety is checked, not proved.** The runs show that the model's referee found no violation in these runs; they do not prove Raft safe. Ticks are not milliseconds, so the timing results are compared with the paper only in words.
- **No measured systems.** The tables were made by the model itself; nothing here depends on outside data or on real deployments.

## How to run it

Run the cells from top to bottom. It reads only the files in `data/`, needs no network, and takes a few seconds. It uses pandas, numpy and matplotlib.
""")

nb = nbf.v4.new_notebook()
nb["cells"] = cells
nb["metadata"] = {"kernelspec": {"display_name": "Python 3", "language": "python", "name": "python3"}, "language_info": {"name": "python"}}
nbf.write(nb, out)
print("wrote", out)
