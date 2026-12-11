#!/usr/bin/env python3
"""Independent reference for src/resilience_indicators.nls.

Writes cases.tsv (id, NetLogo expression returning a list, expected values) from the method as
stated in the header of the .nls file, in plain Python floats, in the same order of operations.
Only + - * / and sqrt are used where the result is compared bit for bit; mutINFO (ln) cases have ids starting `tol-` and are compared to 1e-12.

    python resilience_ref.py            # write cases.tsv
    python resilience_ref.py --check    # also compare every indicator with numpy / scipy (needs them)

Test data are made here from a fixed linear congruential generator, rounded to 6 decimals so the
literals are the same doubles in NetLogo and Python.
"""
import math
import sys


class Lcg:
    def __init__(self, seed):
        self.s = seed

    def uniform(self):
        self.s = (self.s * 6364136223846793005 + 1442695040888963407) % (1 << 64)
        return ((self.s >> 11) + 0.5) / (1 << 53)

    def normal(self):
        u1, u2 = self.uniform(), self.uniform()
        return math.sqrt(-2.0 * math.log(u1)) * math.cos(2.0 * math.pi * u2)


def r6(x):
    return round(x, 6)


def drifting_ar1(n, phi0, phi1, sigma, seed):
    g = Lcg(seed)
    out, x = [], 0.0
    for t in range(n):
        phi = phi0 + (phi1 - phi0) * t / (n - 1)
        x = phi * x + sigma * g.normal()
        out.append(r6(x + 10.0))
    return out


def coupled(n, p, seed, drift):
    """p variables sharing a slow common factor whose persistence rises (drift=True) or not."""
    g = Lcg(seed)
    f, cols = 0.0, [[] for _ in range(p)]
    for t in range(n):
        phi = (0.2 + 0.7 * t / (n - 1)) if drift else 0.2
        f = phi * f + g.normal()
        for i in range(p):
            cols[i].append(r6(5.0 + (0.5 + 0.3 * i) * f + 0.8 * g.normal()))
    return cols


# ---------------------------------------------------------------- the method, as in the .nls

def mean(xs):
    t = 0.0
    for v in xs:
        t += v
    return t / len(xs)


def sd(xs):
    m = mean(xs)
    ss = 0.0
    for v in xs:
        ss += (v - m) * (v - m)
    return math.sqrt(ss / (len(xs) - 1))


def ar1(xs):
    m, n = mean(xs), len(xs)
    num = den = 0.0
    for i in range(n):
        d = xs[i] - m
        den += d * d
        if i < n - 1:
            num += d * (xs[i + 1] - m)
    return 0.0 if den == 0 else num / den


def skew(xs):
    m, s2, s3 = mean(xs), 0.0, 0.0
    for v in xs:
        d = v - m
        s2 += d * d
        s3 += d * d * d
    n = len(xs)
    m2 = s2 / n
    return 0.0 if m2 == 0 else (s3 / n) / (m2 * math.sqrt(m2))


def kurt(xs):
    m, s2, s4 = mean(xs), 0.0, 0.0
    for v in xs:
        d = v - m
        s2 += d * d
        s4 += d * d * d * d
    n = len(xs)
    m2 = s2 / n
    return 0.0 if m2 == 0 else (s4 / n) / (m2 * m2)


def rr(xs):
    r = ar1(xs)
    return 0.0 if r <= 0 else 1.0 / r


def dr(xs):
    """Density ratio of the fitted AR(1) spectrum: ((1 + ar1) / (1 - ar1))^2."""
    r = ar1(xs)
    if r == 1:
        return 0.0
    q = (1 + r) / (1 - r)
    return q * q


def cv(xs):
    m = mean(xs)
    return 0.0 if m == 0 else sd(xs) / m


UNI = {"sd": sd, "cv": cv, "ar1": ar1, "skew": skew, "kurt": kurt, "rr": rr, "dr": dr}


def kendall(ys):
    n, s, ties = len(ys), 0, 0
    for i in range(n - 1):
        for j in range(i + 1, n):
            if ys[j] > ys[i]:
                s += 1
            elif ys[j] < ys[i]:
                s -= 1
            else:
                ties += 1
    n0 = n * (n - 1) / 2
    return 0.0 if n0 - ties <= 0 else s / math.sqrt(n0 * (n0 - ties))


def rolling(f, xs, pct):
    n = len(xs)
    w = math.floor(n * pct / 100 + 0.5)
    return [f(xs[i:i + w]) for i in range(n - w + 1)]


def expanding(f, xs, burn):
    return [f(xs[:t]) for t in range(burn, len(xs) + 1)]


def ez(vals):
    """Each value standardized by the mean and SD of the values up to and including it (0 for the
    first value and wherever the SD is 0)."""
    out = []
    for j in range(len(vals)):
        if j < 1:
            out.append(0.0)
        else:
            prev = vals[:j + 1]
            s = sd(prev)
            out.append(0.0 if s == 0 else (vals[j] - mean(prev)) / s)
    return out


SIGN = {"rr": -1.0}


def composite(lists):
    out = list(lists[0])
    for l in lists[1:]:
        out = [a + b for a, b in zip(out, l)]
    return out


def signals(st, thr, tail):
    if tail == "two":
        return [1 if abs(s) > thr else 0 for s in st]
    return [1 if s > thr else 0 for s in st]


def warnings(sig, consecutive):
    if not consecutive:
        return sig
    out, prev = [], 0
    for s in sig:
        out.append(1 if (s == 1 and prev == 1) else 0)
        prev = s
    return out


def detrend(xs):
    n = len(xs)
    sx = n * (n + 1) / 2
    sxx = n * (n + 1) * (2 * n + 1) / 6
    sy = sxy = 0.0
    for i, y in enumerate(xs, 1):
        sy += y
        sxy += i * y
    slope = (n * sxy - sx * sy) / (n * sxx - sx * sx)
    icpt = (sy - slope * sx) / n
    return [y - (icpt + slope * i) for i, y in enumerate(xs, 1)]


# ---- matrices

def cov_matrix(cols):
    p, n = len(cols), len(cols[0])
    means = [mean(c) for c in cols]
    cen = [[v - m for v in c] for c, m in zip(cols, means)]
    out = []
    for i in range(p):
        row = []
        for j in range(p):
            if j < i:
                row.append(out[j][i])
            else:
                t = 0.0
                for k in range(n):
                    t += cen[i][k] * cen[j][k]
                row.append(t / (n - 1))
        out.append(row)
    return out


def standardize(cols):
    res = []
    for c in cols:
        m, s = mean(c), sd(c)
        res.append([(v - m) / s for v in c])
    return res


def chol(a):
    p = len(a)
    l = [[0.0] * p for _ in range(p)]
    for i in range(p):
        for j in range(i + 1):
            s = a[i][j]
            for k in range(j):
                s -= l[i][k] * l[j][k]
            if i == j:
                if s <= 0:
                    raise ValueError("not positive definite")
                l[i][j] = math.sqrt(s)
            else:
                l[i][j] = s / l[j][j]
    return l


def solve_lower(l, b):
    y = []
    for i in range(len(b)):
        s = b[i]
        for k in range(i):
            s -= l[i][k] * y[k]
        y.append(s / l[i][i])
    return y


def solve_upper(l, y):
    p = len(y)
    x = [0.0] * p
    for i in range(p - 1, -1, -1):
        s = y[i]
        for k in range(i + 1, p):
            s -= l[k][i] * x[k]
        x[i] = s / l[i][i]
    return x


def transpose(m):
    return [[row[j] for row in m] for j in range(len(m))]


def rotate_cols(m, p, q, c, s):
    out = []
    for row in m:
        a, b = row[p], row[q]
        r = list(row)
        r[q] = s * a + c * b
        r[p] = c * a - s * b
        out.append(r)
    return out


def eigen(a0):
    p = len(a0)
    a = [list(r) for r in a0]
    v = [[1.0 if i == j else 0.0 for j in range(p)] for i in range(p)]
    sweep, done = 0, False
    while not done and sweep < 60:
        off = dg = 0.0
        for i in range(p):
            dg += a[i][i] * a[i][i]
            for j in range(i + 1, p):
                off += a[i][j] * a[i][j]
        if off == 0 or off <= 1e-28 * dg:
            done = True
        else:
            for q1 in range(p - 1):
                for q2 in range(q1 + 1, p):
                    apq = a[q1][q2]
                    if apq != 0:
                        theta = (a[q2][q2] - a[q1][q1]) / (2 * apq)
                        t = 1.0
                        if theta != 0:
                            t = (1.0 if theta > 0 else -1.0) / (abs(theta) + math.sqrt(theta * theta + 1))
                        c = 1 / math.sqrt(t * t + 1)
                        s = t * c
                        a = transpose(rotate_cols(transpose(rotate_cols(a, q1, q2, c, s)), q1, q2, c, s))
                        v = rotate_cols(v, q1, q2, c, s)
            sweep += 1
    return [a[i][i] for i in range(p)], transpose(v)


def index_of_max(xs):
    b = 0
    for i in range(1, len(xs)):
        if xs[i] > xs[b]:
            b = i
    return b


def index_of_min(xs):
    b = 0
    for i in range(1, len(xs)):
        if xs[i] < xs[b]:
            b = i
    return b


def pc1(cols):
    z = standardize(cols)
    vals, vecs = eigen(cov_matrix(z))
    k = index_of_max(vals)
    vec = vecs[k]
    total = 0.0
    for x in vals:
        total += x
    n = len(z[0])
    scores = []
    for t in range(n):
        s = 0.0
        for i in range(len(z)):
            s += vec[i] * z[i][t]
        scores.append(s)
    return scores, vals[k] / total


def maf_fit(cols):
    """On the standardized columns: (smallest eigenvalue, unit-length eigenvector, sum of eigenvalues)."""
    z = standardize(cols)
    p = len(z)
    s = cov_matrix(z)
    diffs = [[c[t + 1] - c[t] for t in range(len(c) - 1)] for c in z]
    g = cov_matrix(diffs)
    l = chol(s)
    mm = transpose([solve_lower(l, col) for col in transpose(g)])
    cc = [solve_lower(l, r) for r in mm]
    sym = [[(cc[i][j] + cc[j][i]) / 2 for j in range(p)] for i in range(p)]
    vals, vecs = eigen(sym)
    k = index_of_min(vals)
    a = solve_upper(l, vecs[k])
    nrm = 0.0
    for x in a:
        nrm += x * x
    nrm = math.sqrt(nrm)
    total = 0.0
    for x in vals:
        total += x
    return vals[k], [x / nrm for x in a], total


def maf_scores(z, a):
    means = [mean(c) for c in z]
    out = []
    for t in range(len(z[0])):
        s = 0.0
        for i in range(len(z)):
            s += a[i] * (z[i][t] - means[i])
        out.append(s)
    return out


def entropy_of_counts(counts, n):
    s = 0.0
    for c in sorted(counts):
        s += c * math.log(c)
    return math.log(n) - s / n


def equal_freq_bins(col, bins):
    """Equal-frequency bin numbers (0-based) by the rule of infotheo's discEF: sort; freq = n div
    bins, md = n mod bins; the upper edges are the sorted values at positions freq - 1, then freq
    further on each time (one position later for the first md edges); the last edge is the maximum
    + 0.01; a value goes to the first bin whose edge is >= it."""
    n = len(col)
    srt = sorted(col)
    freq, md = n // bins, n % bins
    sp = freq - 1
    edges = []
    for _ in range(bins - 1):
        if md > 0:
            edges.append(srt[sp + 1])
            md -= 1
        else:
            edges.append(srt[sp])
        sp += freq
    edges.append(srt[-1] + 0.01)
    return [next(k for k, e in enumerate(edges) if v <= e) for v in col]


def mutual_information(cols, bins=5):
    """Multi-information of equal-frequency discretized columns: sum of the marginal entropies
    minus the joint entropy, natural logarithms."""
    n = len(cols[0])
    codes = [equal_freq_bins(c, bins) for c in cols]
    marg = 0.0
    for b in codes:
        cnt = [0] * bins
        for v in b:
            cnt[v] += 1
        marg += entropy_of_counts([c for c in cnt if c > 0], n)
    keys = []
    for t in range(n):
        key, mult = 0, 1
        for b in codes:
            key += b[t] * mult
            mult *= bins
        keys.append(key)
    keys.sort()
    counts, run = [], 1
    for t in range(1, n):
        if keys[t] == keys[t - 1]:
            run += 1
        else:
            counts.append(run)
            run = 1
    counts.append(run)
    return marg - entropy_of_counts(counts, n)


def multi(name, cols):
    if name == "meanSD":
        return mean([sd(c) for c in cols])
    if name == "maxSD":
        return max(sd(c) for c in cols)
    if name == "meanAR":
        return mean([ar1(c) for c in cols])
    if name == "maxAR":
        return max(ar1(c) for c in cols)
    if name == "eigenCOV":
        return max(eigen(cov_matrix(standardize(cols)))[0])
    if name == "maxCOV":
        s = cov_matrix(standardize(cols))
        best = s[0][1]
        for i in range(len(s)):
            for j in range(i + 1, len(s)):
                if s[i][j] > best:
                    best = s[i][j]
        return best
    if name == "pcaSD":
        return sd(pc1(cols)[0])
    if name == "pcaAR":
        return ar1(pc1(cols)[0])
    if name == "pcaVAR":
        return pc1(cols)[1]
    if name == "eigenMAF":
        lam, _a, tot = maf_fit(cols)
        return 0 - lam / tot
    if name == "mafAR":
        return ar1(maf_scores(standardize(cols), maf_fit(cols)[1]))
    if name == "mafSD":
        return sd(maf_scores(standardize(cols), maf_fit(cols)[1]))
    if name == "mutINFO":
        return mutual_information(cols)
    raise KeyError(name)


MULTI = ["meanSD", "maxSD", "meanAR", "maxAR", "eigenCOV", "maxCOV", "pcaSD", "pcaAR",
         "pcaVAR", "eigenMAF", "mafAR", "mafSD", "mutINFO"]


def multi_rolling(name, cols, pct):
    n = len(cols[0])
    w = math.floor(n * pct / 100 + 0.5)
    return [multi(name, [c[i:i + w] for c in cols]) for i in range(n - w + 1)]


def multi_expanding(name, cols, burn):
    return [multi(name, [c[:t] for c in cols]) for t in range(burn, len(cols[0]) + 1)]


def multi_strength(vals):
    return [0.0] + ez(ez(vals)[1:])


def uni_strength(xs, names, burn):
    lists = []
    for nm in names:
        z = ez(expanding(UNI[nm], xs, burn))
        sg = SIGN.get(nm, 1.0)
        lists.append([sg * v for v in z])
    return ez(composite(lists))


# ---------------------------------------------------------------- cases

def lit(v):
    if isinstance(v, list):
        return "[" + " ".join(lit(x) for x in v) + "]"
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, str):
        return '"' + v + '"'
    return repr(float(v))


def vals(v):
    return ",".join(repr(float(x)) for x in (v if isinstance(v, list) else [v]))


def build():
    cases = []

    def one(cid, expr, want, tol=False):
        cases.append(("tol-" + cid if tol else cid, "(list " + expr + ")", [want]))

    def many(cid, expr, want, tol=False):
        cases.append(("tol-" + cid if tol else cid, expr, want))

    series = {
        "drift": drifting_ar1(120, 0.1, 0.9, 1.0, 11),
        "flat": drifting_ar1(120, 0.3, 0.3, 1.0, 12),
        "short": drifting_ar1(24, 0.2, 0.7, 1.0, 13),
    }
    for sname, xs in series.items():
        L = lit(xs)
        for m, f in UNI.items():
            one(f"{sname}-{m}", f'ews-uni-metric "{m}" {L}', f(xs))
    xs = series["drift"]
    L = lit(xs)
    for m, f in UNI.items():
        tol = False
        rv = rolling(f, xs, 50)
        many(f"drift-rolling-{m}", f'ews-rolling-values {L} "{m}" 50', rv, tol)
        one(f"drift-rolling-tau-{m}", f'ews-rolling-tau {L} "{m}" 50', kendall(rv), tol)
        ev = expanding(f, xs, 30)
        many(f"drift-expanding-{m}", f'ews-expanding-values {L} "{m}" 30', ev, tol)
        many(f"drift-ez-{m}", f'ews-expanding-z ews-expanding-values {L} "{m}" 30', ez(ev), tol)
    for names in (["sd"], ["ar1"], ["sd", "ar1"], ["ar1", "rr"], ["sd", "cv", "skew", "kurt"], ["sd", "dr"]):
        tag = "+".join(names)
        lst = "(list " + " ".join(lit(n) for n in names) + ")"
        st = uni_strength(xs, names, 30)
        many(f"drift-strength-{tag}", f"ews-expanding-strength {L} {lst} 30", st, False)
    names = ["sd", "ar1"]
    st = uni_strength(xs, names, 30)
    many("drift-composite", "ews-composite (list " + " ".join(f'(ews-expanding-z ews-expanding-values {L} "{n}" 30)' for n in names) + ")",
         composite([ez(expanding(UNI[n], xs, 30)) for n in names]))
    for tail in ("one", "two"):
        sg = signals(st, 1.0, tail)
        many(f"drift-signals-{tail}", f'ews-signals (ews-expanding-strength {L} (list "sd" "ar1") 30) 1 "{tail}"', sg)
        for cons in (True, False):
            many(f"drift-warnings-{tail}-{'cons' if cons else 'single'}",
                 f'ews-expanding-warnings {L} (list "sd" "ar1") 30 1 "{tail}" {lit(cons)}', warnings(sg, cons))
    many("drift-detrend", f"ews-detrend-linear {L}", detrend(xs))
    for pct in (30, 75):
        one(f"drift-rolling-tau-ar1-{pct}", f'ews-rolling-tau {L} "ar1" {pct}', kendall(rolling(ar1, xs, pct)))

    # multivariate
    for cname, cols in (("mdrift", coupled(60, 3, 21, True)), ("mflat", coupled(60, 3, 22, False)), ("m5", coupled(70, 5, 23, True))):
        C = lit(cols)
        for m in MULTI:
            one(f"{cname}-{m}", f'ews-multi-metric "{m}" {C}', multi(m, cols), m == "mutINFO")
        lam = maf_fit(cols)[0]
        one(f"{cname}-maf-lambda", f"ews-maf-lambda {C}", lam)
    cols = coupled(60, 3, 21, True)
    C = lit(cols)
    for m in MULTI:
        tol = m == "mutINFO"
        rv = multi_rolling(m, cols, 50)
        many(f"mdrift-rolling-{m}", f'ews-multi-rolling-values {C} "{m}" 50', rv, tol)
        one(f"mdrift-rolling-tau-{m}", f'ews-multi-rolling-tau {C} "{m}" 50', kendall(rv), tol)
    for m in ("meanAR", "eigenCOV", "eigenMAF", "mafSD"):
        ev = multi_expanding(m, cols, 40)
        many(f"mdrift-expanding-{m}", f'ews-multi-expanding-values {C} "{m}" 40', ev)
        many(f"mdrift-strength-{m}", f'ews-multi-expanding-strength {C} "{m}" 40', multi_strength(ev))
    return cases


def write(path):
    cases = build()
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        for i, (cid, expr, want) in enumerate(cases):
            f.write(f"{i:04d}-{cid}\t{expr}\t{vals(want)}\n")
    return len(cases)


# ---------------------------------------------------------------- independent checks (numpy / scipy)

def check():
    import numpy as np
    import scipy.linalg as sl
    import scipy.stats as st

    worst = 0.0

    def cmp(label, got, want, tol=1e-9):
        nonlocal worst
        err = abs(got - want) / max(1.0, abs(want))
        worst = max(worst, err)
        assert err < tol, (label, got, want)

    for sname, xs in (("drift", drifting_ar1(120, 0.1, 0.9, 1.0, 11)), ("flat", drifting_ar1(120, 0.3, 0.3, 1.0, 12))):
        a = np.array(xs)
        cmp(sname + " sd", sd(xs), a.std(ddof=1))
        cmp(sname + " skew", skew(xs), st.skew(a))
        cmp(sname + " kurt", kurt(xs), st.kurtosis(a, fisher=False))
        d = a - a.mean()
        cmp(sname + " ar1", ar1(xs), (d[:-1] * d[1:]).sum() / (d * d).sum())
        rv = rolling(ar1, xs, 50)
        cmp(sname + " tau", kendall(rv), st.kendalltau(np.arange(len(rv)), rv).statistic)
        cmp(sname + " dr", dr(xs), ((1 + ar1(xs)) / (1 - ar1(xs))) ** 2)
        det = np.polyval(np.polyfit(np.arange(1, 121), a, 1), np.arange(1, 121))
        cmp(sname + " detrend", detrend(xs)[5], (a - det)[5])
    cols = coupled(70, 5, 23, True)
    X = np.array(cols)
    R = np.corrcoef(X)
    cmp("eigenCOV", multi("eigenCOV", cols), np.linalg.eigvalsh(R).max())
    cmp("maxCOV", multi("maxCOV", cols), np.max(R[np.triu_indices(5, 1)]))
    w, v = np.linalg.eigh(R)
    Z = (X - X.mean(1, keepdims=True)) / X.std(1, ddof=1, keepdims=True)
    pcs = v[:, -1] @ Z
    cmp("pcaSD", multi("pcaSD", cols), pcs.std(ddof=1))
    cmp("pcaVAR", multi("pcaVAR", cols), w[-1] / w.sum())
    G = np.cov(np.diff(Z, axis=1))
    ev, evec = sl.eigh(G, R)
    cmp("maf lambda", maf_fit(cols)[0], ev[0])
    cmp("eigenMAF", multi("eigenMAF", cols), -ev[0] / ev.sum())
    a = evec[:, 0] / np.linalg.norm(evec[:, 0])
    proj = a @ Z
    cmp("mafSD", multi("mafSD", cols), proj.std(ddof=1))
    # multi-information of the discretized columns, by numpy
    n = X.shape[1]
    codes = np.array([equal_freq_bins(list(row), 5) for row in X])
    def H(labels):
        _, c = np.unique(labels, axis=0, return_counts=True)
        q = c / n
        return -(q * np.log(q)).sum()
    mi = sum(H(codes[i]) for i in range(5)) - H(codes.T)
    cmp("mutINFO", multi("mutINFO", cols), mi)
    print(f"all independent checks agree (worst relative difference {worst:.2e})")


if __name__ == "__main__":
    here = __file__.rsplit("resilience_ref.py", 1)[0]
    print(write(here + "cases.tsv"), "cases written")
    if "--check" in sys.argv:
        check()
