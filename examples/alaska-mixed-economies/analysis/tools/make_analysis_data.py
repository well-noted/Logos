"""Make analysis/data/layer-keys.csv from the layer keys of the replication, and copy the curves of Fig. 3.

    python analysis/tools/make_analysis_data.py

Reads corpus/multiplex/alaska/<community>.layers (at the root of the repository that holds this model)
and writes one table with a row per layer of every community. data/baggio-fig3.csv is copied unchanged.
The edge files stay where they are, in data/alaska/; the notebook reads them there.
"""
import csv
import pathlib
import shutil

here = pathlib.Path(__file__).resolve().parents[1]
model = here.parent
keys = model.parents[1] / "corpus" / "multiplex" / "alaska"
rows = []
for community in ("Wainwright", "Kaktovik", "Venetie"):
    for line in open(keys / f"{community}.layers", encoding="utf-8"):
        if line.startswith("#") or not line.strip():
            continue
        p = line.split()
        d = dict(x.split("=", 1) for x in p[3:])
        rows.append({"community": community, "layer": int(p[0]), "name": p[1], "label": d.get("label", ""),
                     "resource": d.get("resource", ""), "category": d.get("category", ""),
                     "relation": d.get("relation", ""), "unit": d.get("unit", ""), "role": d.get("role", "")})
with open(here / "data" / "layer-keys.csv", "w", encoding="utf-8", newline="") as f:
    w = csv.DictWriter(f, fieldnames=list(rows[0]), lineterminator="\n")
    w.writeheader()
    w.writerows(rows)
shutil.copyfile(model / "data" / "baggio-fig3.csv", here / "data" / "baggio-fig3.csv")
print(len(rows), "layers")
