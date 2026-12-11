"""Builds fixture-expected.csv and ln-probe.csv from qw_reference.py.

Usage (in this folder, Python 3):  python -I make_fixtures.py

* fixture-expected.csv: the output of `qw_reference.py fixture-graves.csv fixture-types.csv`
  as rows kind,id,field,value (17 significant digits). The script also checks that the
  reference's text equals expected-definition-5.4.txt, the block copied from section 5.4 of
  the shared index definition, so that the CSV is the definition's numbers and not just a
  re-run.
* ln-probe.csv: x and fdlibm's log(x) (qw_reference.py's fdlog, checked against Java's
  StrictMath.log by the definition's author) for values that exercise every branch of the
  algorithm. The Rust test compares NetLogo's `ln` on x with it, bit for bit.
"""
import csv
import random
import subprocess
import sys

ref = subprocess.run(
    [sys.executable, "-I", "qw_reference.py", "fixture-graves.csv", "fixture-types.csv"],
    check=True, capture_output=True, text=True,
).stdout
want = open("expected-definition-5.4.txt", encoding="utf-8").read()
norm = lambda t: [ln.rstrip() for ln in t.strip().splitlines()]
if norm(ref) != norm(want):
    sys.exit("the reference output differs from section 5.4 of the definition")

rows = []
mode = None
for line in ref.splitlines():
    if line.startswith("# type weights"):
        mode = "w"
        continue
    if line.startswith("# per grave"):
        mode = "g"
        continue
    if line.startswith("# group"):
        mode = "s"
        continue
    f = line.split()
    if mode == "w":
        rows.append(("weight", f[0], "weight", f[1]))
        rows.append(("weight", f[0], "childonly", "true" if len(f) > 2 else "false"))
    elif mode == "g":
        for name, v in zip(("tot1", "prestige_total", "count_bonus", "combined_total", "wealth6", "material5"), f[1:]):
            rows.append(("grave", f[0], name, v))
    elif mode == "s":
        for name, v in zip(("gini", "mean", "absolute"), f[2:]):
            rows.append(("group", f[0] + ":" + f[1], name, v))
with open("fixture-expected.csv", "w", newline="", encoding="utf-8") as fh:
    w = csv.writer(fh, lineterminator="\n")
    w.writerow(["kind", "id", "field", "value"])
    w.writerows(rows)

src = open("qw_reference.py", encoding="utf-8").read()
a = src.index("LN2_HI =")
b = src.index("# ---- end fdlibm log ----")
ns = {}
exec("import struct\n" + src[a:b], ns)  # noqa: S102 (our own file)
fdlog = ns["fdlog"]
rnd = random.Random(20261203)
xs = [float(i) for i in range(1, 201)]
xs += [1.0 + k * 2.0**-20 for k in range(-40, 41) if k != 0]
xs += [2.0**k for k in range(-30, 31)]
xs += [rnd.uniform(0.0, 10.0) for _ in range(900)]
xs += [rnd.uniform(0.5, 2.0) for _ in range(500)]
xs += [10.0 ** rnd.uniform(-8.0, 8.0) for _ in range(900)]
xs += [5e-324, 1e-310, 2.2250738585072014e-308, 1.7976931348623157e308]
with open("ln-probe.csv", "w", newline="", encoding="utf-8") as fh:
    w = csv.writer(fh, lineterminator="\n")
    w.writerow(["x", "ln"])
    for x in xs:
        w.writerow([repr(x), repr(fdlog(x))])
print("rows", len(rows), "ln probes", len(xs))
