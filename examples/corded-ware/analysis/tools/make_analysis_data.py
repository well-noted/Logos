"""Make analysis/data/claim-runs.csv from the saved claim-run tables (in the run records).

    python analysis/tools/make_analysis_data.py

One row per mechanism and seed (80 rows). Reads the four BehaviorSpace tables written by tests/check_claims.py
and keeps only the reported values, unpacked into plain columns. Nothing is re-run.
"""
import csv
import pathlib

csv.field_size_limit(1 << 30)
here = pathlib.Path(__file__).resolve().parents[1]
src = here.parents[2] / "research" / "corded-ware" / "runs" / "claims"
EXPS = {"claims-takeover": "takeover", "claims-out-migration": "out-migration",
        "claims-drift": "drift", "claims-takeover-adorn": "takeover-adorn"}
PH = ["early", "middle", "late"]
W = ["gini", "mean", "abs", "top10", "cgini", "cmean", "cabs"]
AGES = ["infans", "juvenis", "adultus", "maturus"]


def nums(cell):
    return [float(x) for x in cell.strip("[]").split()]


cols = ["mechanism", "seed", "m417_share_2475", "early_graves_2850_2800", "early_graves_2750_2725",
        "m417_graves_share_2900_2600", "m417_graves_share_2600_2300", "lineage_wealth_rbc", "small_sample_rbc6",
        "reproductive_advantage", "richest_late_child_is_girl"]
cols += [f"adna_{k}" for k in ("m417_early", "lineages_early", "m417_late", "lineages_late")]
cols += [f"{ph}_{w}" for ph in PH for w in W]
cols += [f"ages_{ph}_{a}" for ph in PH for a in AGES]
rows = []
for exp, mech in EXPS.items():
    t = list(csv.reader(open(src / f"{exp}.csv", encoding="utf-8", newline="")))
    h = next(i for i, r in enumerate(t) if r and r[0] == "[run number]")
    for r in t[h + 1:]:
        if not r or not r[0].isdigit():
            continue
        d = dict(zip(t[h], r))
        w, ages, adna = nums(d["claim-wealth"]), nums(d["claim-ages"]), nums(d["adna-sample genomes-per-phase"])
        row = {"mechanism": mech, "seed": int(float(d["seed"])), "m417_share_2475": float(d["m417-2475"]),
               "early_graves_2850_2800": float(d["early-line-male-graves 2850 2800"]),
               "early_graves_2750_2725": float(d["early-line-male-graves 2750 2725"]),
               "m417_graves_share_2900_2600": float(d["m417-share-of-male-graves 2900 2600"]),
               "m417_graves_share_2600_2300": float(d["m417-share-of-male-graves 2600 2300"]),
               "lineage_wealth_rbc": float(d["lineage-wealth-rbc"]), "small_sample_rbc6": float(d["small-sample-rbc 6"]),
               "reproductive_advantage": float(d["reproductive-advantage"]),
               "richest_late_child_is_girl": int(float(d["richest-late-child-female?"]))}
        for k, v in zip(("m417_early", "lineages_early", "m417_late", "lineages_late"), adna):
            row[f"adna_{k}"] = v
        for i, ph in enumerate(PH):
            for j, name in enumerate(W):
                row[f"{ph}_{name}"] = w[7 * i + j]
            for j, a in enumerate(AGES):
                row[f"ages_{ph}_{a}"] = ages[4 * i + j]
        rows.append(row)
rows.sort(key=lambda r: (list(EXPS.values()).index(r["mechanism"]), r["seed"]))
with open(here / "data" / "claim-runs.csv", "w", encoding="utf-8", newline="") as f:
    wr = csv.DictWriter(f, fieldnames=cols, lineterminator="\n")
    wr.writeheader()
    wr.writerows(rows)
print(len(rows), "rows,", len(cols), "columns")
