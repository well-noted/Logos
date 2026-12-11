"""Write the model's data files in data/ (each beside a hand-written .dictionary.toml).

    python tools/make_data.py [RAW-DIR]

- nr2026-fig10-age-shares.csv, nr2026-fig12-inequality.csv, nr2026-wealth-summary.csv: values digitized from
  the vector drawing of Nørtoft and Rohrlach 2026 (JNA 28: 215-263), Figs. 10 and 12, and read from its text
  (pp. 243-245). Typed in here from the digitizing run.
- papac2021-y-lineages.csv: Corded Ware men from Papac et al. 2021 with a Y-haplogroup and a date range, from
  the Nørtoft and Rohrlach Zenodo deposit (doi:10.5281/zenodo.23882268, CC BY 4.0): Papac_Yhaplo.csv joined to
  the compiled genome table genomes_Czech.dbf. Needs RAW-DIR, the deposit's extracted folder (default: the
  environment variable CORDED_WARE_RAW). Skipped with a note if it isn't there.
- papac2021-y-summary.csv: the counts Papac et al. 2021 state in their text.
"""
import csv
import os
import pathlib
import struct
import sys

here = pathlib.Path(__file__).resolve().parents[1]
data = here / "data"


def write(name, header, rows):
    with open(data / name, "w", encoding="utf-8", newline="\n") as f:
        w = csv.writer(f, lineterminator="\n")
        w.writerow(header)
        w.writerows(rows)
    print("wrote", name, len(rows), "rows")


def figures():
    write("nr2026-fig10-age-shares.csv", ["phase", "infans_pct", "juvenis_pct", "adultus_pct", "maturus_pct"], [
        ["early", 27.0, 10.8, 24.3, 37.8],
        ["middle", 17.9, 7.7, 56.4, 17.9],
        ["late", 31.3, 12.1, 37.4, 19.2],
    ])
    write("nr2026-fig12-inequality.csv",
          ["region", "phase", "cai", "wcai", "absolute_mean", "absolute_median", "absolute_child", "wealth_mean_line"], [
              ["Bohemia", "early", 0.746, 0.702, 0.192, 0.177, 0.150, 0.238],
              ["Bohemia", "middle", 0.666, 0.615, 0.259, 0.244, 0.192, 0.386],
              ["Bohemia", "late", 0.656, 0.600, 0.281, 0.247, 0.192, 0.436],
              ["Moravia", "middle", 0.758, 0.722, 0.717, 0.529, 0.285, 1.091],
              ["Moravia", "late", 0.699, 0.670, 0.600, 0.435, 0.334, 0.977],
          ])
    write("nr2026-wealth-summary.csv",
          ["region", "phase", "adults", "nonadults", "mean", "max", "top10_share", "top20_share", "top30_share",
           "bottom10_share", "bottom30_share"], [
              ["Bohemia", "early", 29, 13, 0.12, 0.33, 0.16, 0.34, "", 0.035, 0.14],
              ["Bohemia", "middle", 40, 12, 0.26, 0.74, 0.22, 0.38, "", 0.035, 0.15],
              ["Bohemia", "late", 77, 40, 0.31, 1.14, 0.25, 0.41, "", 0.035, 0.12],
              ["Moravia", "middle", 26, 12, 0.97, 4.41, 0.29, "", 0.54, "", ""],
              ["Moravia", "late", 26, 10, 0.85, 2.12, 0.19, "", 0.51, "", ""],
          ])
    write("papac2021-y-summary.csv", ["group", "date_rule", "men", "r1a_m417", "r1b_l151", "lineages"], [
        ["early", "mean date before 2600 BCE", 11, 3, 6, 5],
        ["late", "mean date 2600 BCE or later", 11, 10, "", 1],
    ])


def dbf_rows(path):
    b = open(path, "rb").read()
    n, hlen, rlen = struct.unpack("<IHH", b[4:12])
    fields, pos = [], 32
    while b[pos] != 0x0D:
        fields.append((b[pos:pos + 11].split(b"\0")[0].decode("latin-1"), b[pos + 16]))
        pos += 32
    out = []
    for r in range(n):
        rec = b[hlen + r * rlen: hlen + (r + 1) * rlen]
        if rec[:1] == b"*":
            continue
        p, row = 1, {}
        for name, fl in fields:
            row[name] = rec[p:p + fl].decode("utf-8", "replace").strip()
            p += fl
        out.append(row)
    return out


def clade(h):
    h = h.replace(" ", "")
    if h.startswith("R1a-M417"):
        return "R1a-M417"
    if h.startswith("R1a"):
        return "R1a (unresolved)"
    if h.startswith("R1b-Z2103"):
        return "R1b-Z2103"
    if h.startswith("R1b"):
        return "R1b-L151"  # L151, U106, P310 and M269 (unresolved upstream of L151) counted together
    if h.startswith("Q1b"):
        return "Q1b"
    if h.startswith("I2"):
        return "I2"
    return h


def lineages(raw):
    base = pathlib.Path(raw) / "CzechGraves" / "analysis" / "data" / "raw_data"
    yfile, dbf = base / "geodata" / "Papac_Yhaplo.csv", base / "geodata" / "genomes_Czech.dbf"
    if not (yfile.is_file() and dbf.is_file()):
        print("skipped papac2021-y-lineages.csv: no deposit folder at", raw)
        return
    ys = {}
    for line in yfile.read_text(encoding="utf-8", errors="replace").splitlines()[1:]:
        p = [x.strip('" ') for x in line.split("\t")]
        if len(p) >= 2 and p[1]:
            ys[p[0]] = p[1]
    rows = []
    for r in dbf_rows(dbf):
        if r["id"] not in ys or r["arch_perio"] != "Corded Ware" or "Papac" not in r["publicatio"]:
            continue
        a, b = int(r["start_int"]), int(r["end_int"])
        mid = (a + b) / 2
        rows.append([r["id"], -a, -b, -mid, ys[r["id"]], clade(ys[r["id"]]), "early" if mid < -2600 else "late",
                     r["kinship"] or ""])
    rows.sort(key=lambda x: (-x[3], x[0]))
    write("papac2021-y-lineages.csv", ["individual", "start_bce", "end_bce", "mid_bce", "y_haplogroup", "clade",
                                       "papac_group_by_midpoint", "first_degree_relative"], rows)


if __name__ == "__main__":
    figures()
    lineages(sys.argv[1] if len(sys.argv) > 1 else os.environ.get("CORDED_WARE_RAW", ""))
