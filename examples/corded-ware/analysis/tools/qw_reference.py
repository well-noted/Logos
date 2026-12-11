"""Reference computation of the grave-wealth index on the fixture table.

Plain Python floats (IEEE 754 binary64), every sum an explicit left-to-right loop
in the order stated in index-definition.md. No sum(), statistics or numpy.
Usage: python -I qw_reference.py fixture-graves.csv fixture-types.csv
"""
import csv
import math
import struct
import sys

# ---- fdlibm log (Java StrictMath.log), used by the IHS step ----

LN2_HI = 6.93147180369123816490e-01
LN2_LO = 1.90821492927058770002e-10
TWO54 = 1.80143985094819840000e+16
LG1 = 6.666666666666735130e-01
LG2 = 3.999999999940941908e-01
LG3 = 2.857142874366239149e-01
LG4 = 2.222219843214978396e-01
LG5 = 1.818357216161805012e-01
LG6 = 1.531383769920937332e-01
LG7 = 1.479819860511658591e-01


def _hi(x):
    return struct.unpack("<q", struct.pack("<d", x))[0] >> 32


def _set_hi(x, hi):
    bits = struct.unpack("<Q", struct.pack("<d", x))[0]
    bits = ((hi & 0xFFFFFFFF) << 32) | (bits & 0xFFFFFFFF)
    return struct.unpack("<d", struct.pack("<Q", bits))[0]


def fdlog(x):
    hx = _hi(x)
    lx = struct.unpack("<Q", struct.pack("<d", x))[0] & 0xFFFFFFFF
    k = 0
    if hx < 0x00100000:
        if ((hx & 0x7FFFFFFF) | lx) == 0:
            return float("-inf")
        if hx < 0:
            return float("nan")
        k -= 54
        x *= TWO54
        hx = _hi(x)
    if hx >= 0x7FF00000:
        return x + x
    k += (hx >> 20) - 1023
    hx &= 0x000FFFFF
    i = (hx + 0x95F64) & 0x100000
    x = _set_hi(x, hx | (i ^ 0x3FF00000))
    k += i >> 20
    f = x - 1.0
    if (0x000FFFFF & (2 + hx)) < 3:
        if f == 0.0:
            if k == 0:
                return 0.0
            dk = float(k)
            return dk * LN2_HI + dk * LN2_LO
        R = f * f * (0.5 - 0.33333333333333333 * f)
        if k == 0:
            return f - R
        dk = float(k)
        return dk * LN2_HI - ((R - dk * LN2_LO) - f)
    s = f / (2.0 + f)
    dk = float(k)
    z = s * s
    i = hx - 0x6147A
    w = z * z
    j = 0x6B851 - hx
    t1 = w * (LG2 + w * (LG4 + w * LG6))
    t2 = z * (LG1 + w * (LG3 + w * (LG5 + w * LG7)))
    i |= j
    R = t2 + t1
    if i > 0:
        hfsq = 0.5 * f * f
        if k == 0:
            return f - (hfsq - s * (hfsq + R))
        return dk * LN2_HI - ((hfsq - (s * (hfsq + R) + dk * LN2_LO)) - f)
    if k == 0:
        return f - s * (f - R)
    return dk * LN2_HI - ((s * (f - R) - dk * LN2_LO) - f)


# ---- end fdlibm log ----


def f17(x):
    return format(x, ".17g")


def load(path):
    with open(path, newline="", encoding="utf-8") as fh:
        return list(csv.DictReader(fh))


graves = load(sys.argv[1])          # row order = table order (step 0)
types = load(sys.argv[2])           # row order = column order of obj_ columns
tnames = [t["type"] for t in types]
cols = ["obj_" + t for t in tnames]

# Step 1: counts; blank or missing cell -> 0
for g in graves:
    g["count"] = []
    for c in cols:
        v = g.get(c, "")
        g["count"].append(int(v) if v.strip() != "" else 0)
    g["adult"] = int(g["n_adults"]) > 0          # adult-containing grave
    g["pres"] = [1 if n > 0 else 0 for n in g["count"]]

# Step 2: TOT1 = 1 + number of types present (integer, exact)
for g in graves:
    k = 0
    for p in g["pres"]:
        k = k + p
    g["tot1"] = 1 + k

# Step 3: prestige weight per type: mean TOT1 over adult graves with the type;
# child-only types use non-adult graves with the type.
weights, childonly = [], []
for j, t in enumerate(tnames):
    acc, n = 0.0, 0
    for g in graves:
        if g["adult"] and g["pres"][j]:
            acc = acc + float(g["tot1"])
            n = n + 1
    flag = False
    if n == 0:
        for g in graves:
            if (not g["adult"]) and g["pres"][j]:
                acc = acc + float(g["tot1"])
                n = n + 1
        flag = n > 0
    weights.append(acc / n if n > 0 else 0.0)
    childonly.append(flag)

# Step 4-6: per-grave totals, then division for multiple burials
for g in graves:
    acc = 1.0
    for j in range(len(tnames)):
        if g["pres"][j]:
            acc = acc + weights[j]
    pt = acc
    cb = 0.0
    for j in range(len(tnames)):
        if g["pres"][j]:
            cb = cb + (math.sqrt(float(g["count"][j])) - 1.0)
    ct = pt + cb
    na, nn = int(g["n_adults"]), int(g["n_nonadults"])
    d = na if na > 0 else nn
    g["div"] = d
    g["tot1_s"] = float(g["tot1"]) / d
    g["prestige_total"] = pt / d
    g["count_bonus"] = cb / d
    g["combined_total"] = ct / d


def gini_u(xs):
    """Unbiased Gini, fixed operation order (index-definition.md, step 8)."""
    x = sorted(xs)
    n = len(x)
    s, t = 0.0, 0.0
    for i in range(n):
        s = s + float(i + 1) * x[i]
        t = t + x[i]
    g = (2.0 * s / t - float(n + 1)) / float(n - 1)
    mean = t / float(n)
    return g, mean, g * mean


# Level B: the six-measure sum (2026 recipe as read)
N = len(graves)
ngr = []
for j in range(len(tnames)):
    k = 0
    for g in graves:
        k = k + g["pres"][j]
    ngr.append(k)
for g in graves:
    sk, tr, sc = 0.0, 0.0, 0.0
    for j, t in enumerate(types):
        if g["pres"][j]:
            sk = sk + float(g["count"][j]) * float(t["skill_hours"])
            tr = tr + float(g["count"][j]) * float(t["travel_hours"])
            sc = sc + float(N) / float(ngr[j])
    g["skill"], g["travel"], g["scarcity"] = sk, tr, sc
    g["meat"] = float(g["meat_kg"]) if g["meat_kg"].strip() != "" else 0.0
# depth: missing -> median of the non-missing depths (whole table)
dep = sorted(float(g["grave_depth_cm"]) for g in graves if g["grave_depth_cm"].strip() != "")
m = len(dep)
med = dep[m // 2] if m % 2 == 1 else (dep[m // 2 - 1] + dep[m // 2]) / 2.0
for g in graves:
    v = g["grave_depth_cm"].strip()
    g["depth"] = float(v) if v != "" else med

MEAS = ["prestige_total", "skill", "scarcity", "travel", "meat", "depth"]


def ihs(x):
    return fdlog(x + math.sqrt(x * x + 1.0))


for k in MEAS:
    vals = [ihs(g[k]) if k != "depth" else g[k] for g in graves]
    lo, hi = min(vals), max(vals)
    for g, v in zip(graves, vals):
        g["n_" + k] = (v - lo) / (hi - lo) if hi > lo else 0.0
for g in graves:
    acc = 0.0
    for k in MEAS:
        acc = acc + g["n_" + k]
    g["wealth6"] = acc
    acc = 0.0
    for k in MEAS[:5]:
        acc = acc + g["n_" + k]
    g["material5"] = acc

print("# type weights (column order)")
for t, w, c in zip(tnames, weights, childonly):
    print(t, f17(w), "child-only" if c else "")
print("# per grave: id tot1_s prestige_total count_bonus combined_total wealth6 material5")
for g in graves:
    print(g["grave_id"], f17(g["tot1_s"]), f17(g["prestige_total"]), f17(g["count_bonus"]),
          f17(g["combined_total"]), f17(g["wealth6"]), f17(g["material5"]))
print("# group measure gini_u mean absolute")
for grp, sel in (("adults", lambda g: g["adult"]), ("nonadults", lambda g: not g["adult"])):
    for k in ("tot1_s", "prestige_total", "combined_total", "wealth6", "material5"):
        xs = [g[k] for g in graves if sel(g)]
        G, mu, a = gini_u(xs)
        print(grp, k, f17(G), f17(mu), f17(a))
