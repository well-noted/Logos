"""Compare two BehaviorSpace tables of the same experiment, one from NetLogo and one from Logos's
native engine: every metric of every run must be the same number (to the digits each prints).

    python tools/same_numbers.py NETLOGO.csv NATIVE.csv

Runs are matched by their run number. Prints the number of runs and metrics compared and the first
differences; exits 1 if there is any.
"""
import csv
import sys


def load(path):
    with open(path, encoding="utf-8", newline="") as f:
        rows = list(csv.reader(f))
    h = next(i for i, r in enumerate(rows) if r and r[0] == "[run number]")
    hdr = rows[h]
    out = {}
    for r in rows[h + 1:]:
        if r and r[0].isdigit():
            out.setdefault(int(r[0]), []).append(dict(zip(hdr, r)))
    return hdr, out


def num(x):
    try:
        return float(x)
    except ValueError:
        return x


def main():
    ha, a = load(sys.argv[1])
    hb, b = load(sys.argv[2])
    cols = [c for c in ha if c in hb and c not in ("[run number]", "[step]")]
    bad = []
    n = 0
    if sorted(a) != sorted(b):
        print("different run numbers:", len(a), len(b))
        sys.exit(1)
    for run in sorted(a):
        ra, rb = a[run][-1], b[run][-1]
        for c in cols:
            n += 1
            if num(ra[c]) != num(rb[c]):
                bad.append((run, c, ra[c], rb[c]))
    print(f"{len(a)} runs, {len(cols)} columns, {n} values compared; {len(bad)} differ")
    for x in bad[:10]:
        print("  run", x[0], x[1], "NetLogo", x[2], "native", x[3])
    sys.exit(1 if bad else 0)


main()
