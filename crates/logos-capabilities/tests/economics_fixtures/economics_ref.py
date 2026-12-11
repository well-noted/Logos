"""Independent reference for the economics paradigms library (economics-paradigms.nls).

Plain Python 3, standard library only; it never reads the NetLogo file. Each function is written from the
equations of the cited papers (Becker 1968; Battiston et al. 2007 eqs. 9-15, 26-30; Kiyotaki and Moore 1997
eqs. 3, 7, 12, 13a, 16, 18; Arslan et al. 2016 eqs. 6 and 13) or from the stated constructed forms, with the
operation order that the library fixes (left to right; sums in list order). Only + - * / min max abs and
comparisons are used, which are exactly rounded IEEE operations, so a correct NetLogo run gives the same bits.

    python economics_ref.py      writes cases.tsv beside this file and prints a summary

cases.tsv: id <TAB> NetLogo expression <TAB> expected numbers (comma separated; booleans 1/0, lists flattened).
The inputs are made with a seeded generator, so the file is the same on every run.
"""
import pathlib
import random

# ---------------------------------------------------------------- NetLogo text of values


def nl(x):
    if isinstance(x, bool):
        return "true" if x else "false"
    if isinstance(x, int):
        return str(x)
    if isinstance(x, float):
        s = repr(x)
        if "e" in s:
            m, e = s.split("e")
            if "." not in m:
                m += ".0"
            return f"{m}E{int(e)}"
        return s
    if isinstance(x, str):
        return '"' + x + '"'
    if isinstance(x, (list, tuple)):
        return "[" + " ".join(nl(v) for v in x) + "]"
    raise TypeError(x)


def flat(x):
    if isinstance(x, (list, tuple)):
        out = []
        for v in x:
            out += flat(v)
        return out
    if isinstance(x, bool):
        return [1.0 if x else 0.0]
    if isinstance(x, str):
        return []
    return [float(x)]


def fmt(v):
    return repr(float(v))


# ---------------------------------------------------------------- 0. shared


def total(xs):
    t = 0
    for x in xs:
        t = t + x
    return t


# ---------------------------------------------------------------- 1. strategic reporting


def detect_probability(base, slope, stock, scale):
    den = max(1e-9, scale)
    return min(1, max(0, base + (slope * stock) / den))


def overstatement_value(share, revenue, tax, stock, base, slope, scale, pen, rep_cost):
    over = share * revenue
    after = stock + over
    p = detect_probability(base, slope, after, scale)
    return (1 - tax) * over - p * (pen * after + rep_cost)


def reputation_update(rep, detected, loss, recovery):
    if detected:
        return rep * (1 - loss)
    return min(1, rep + recovery * (1 - rep))


def belief_honest(b):
    return b[0] / (b[0] + b[1])


def best_index(vs):
    best = 0
    for i in range(1, len(vs)):
        if vs[i] > vs[best]:
            best = i
    return best


# ---------------------------------------------------------------- 2. ties


def weighted_mean(vs, ws):
    num = 0
    den = 0
    for v, w in zip(vs, ws):
        num = num + v * w
        den = den + w
    return 0 if den == 0 else num / den


def share_at_least(vs, th):
    if not vs:
        return 0
    return sum(1 for v in vs if v >= th) / len(vs)


def scale_by_partner(amount, state, ref):
    return amount * min(1, max(0, state / ref))


# ---------------------------------------------------------------- 3. payoffs


def payoff_record(t, r, basis):
    return [t, r, t if basis == "true" else r, basis]


# ---------------------------------------------------------------- 4. Battiston et al. 2007


def bat_costs(cs, cr, qs, us, ys, ye):
    acc = 0
    for q, u, y in zip(qs, us, ys):
        acc = acc + (q * u) * y
    supply = cs * acc
    resource = cr * ye
    return [supply, resource, supply + resource]


def bat_bankrupt(profit, a, b):
    if a <= 0:
        return True
    return profit / a < -b


def bat_critical_price(a, cost, paid, b):
    return ((0 - b * a) + cost) / paid


def bat_probability(ustar, delta):
    return min(1, max(0, ((ustar - 1) + delta) / (2 * delta)))


def bat_chain(a, u, flows, levels, own, cs, b):
    n = len(a)
    bankrupt = [False] * n
    result = [None] * n
    # suppliers' deliveries into each firm, found by scanning every firm's flows in firm order
    for lvl in range(max(levels), min(levels) - 1, -1):
        for i in [i for i in range(n) if levels[i] == lvl]:
            paid = 0
            for cust, units in flows[i]:
                if cust < 0 or not bankrupt[cust]:
                    paid = paid + units
            supply = 0
            for k in range(n):
                for cust, units in flows[k]:
                    if cust == i:
                        supply = supply + u[k] * units
            revenue = u[i] * paid
            cost = cs * supply + own[i]
            profit = revenue - cost
            bankrupt[i] = bat_bankrupt(profit, a[i], b)
            result[i] = [paid, revenue, cost, profit, bankrupt[i]]
    return result


# ---------------------------------------------------------------- 5. Kiyotaki-Moore and Arslan


def km_limit(qn, k, r, h):
    return (1 - h) * qn * k / r


def km_demand(a, q, qn, r, kp, bp):
    return ((a + q) * kp - r * bp) / (q - qn / r)


def km_persistence(eta, r):
    return 1 / (1 - eta / (r * (1 + eta)))


def km_response(delta, eta, r):
    return (1 / (1 + 1 / eta)) * (1 + (r / (r - 1)) * (1 / eta)) * delta


def lending_pool(caps, cap):
    return min(cap, total([max(0, c) for c in caps]))


def credit_request(target, ceiling, debt, due):
    return max(0, min(target, ceiling) - (debt - due))


def pro_rata(reqs, pool):
    t = total(reqs)
    f = 1
    if t > pool:
        f = pool / t
    return [f * r for r in reqs]


# ---------------------------------------------------------------- cases


def make_cases():
    R = random.Random(20261203)
    cases = []

    def add(name, expr, expected):
        cases.append((f"{len(cases):04d}-{name}", expr, flat(expected)))

    def call(fn, *args):
        return "(" + fn + "".join(" " + nl(a) for a in args) + ")"

    u = R.uniform
    # 1
    for _ in range(40):
        args = (round(u(0, 0.1), 3), u(0, 2), u(0, 50), u(0, 300))
        add("detect-probability", call("ecp-detect-probability", *args), detect_probability(*args))
    for args in [(0.02, 0.5, 10.0, 0), (0.02, 0.5, -5.0, 100.0), (0.9, 0.9, 100.0, 1.0), (0.0, 0.0, 0.0, 0.0)]:
        add("detect-probability-edge", call("ecp-detect-probability", *args), detect_probability(*args))
    for _ in range(25):
        p, f, g = u(0, 1), u(0, 100), u(0, 10)
        add("expected-penalty", call("ecp-expected-penalty", p, f), p * f)
        add("misreport-value", call("ecp-misreport-value", g, p, f), g - p * f)
    for _ in range(40):
        args = (u(0, 0.1), u(50, 500), u(0, 0.35), u(0, 30), u(0, 0.05), u(0, 1.5), u(100, 2000), u(0, 1), u(0, 40))
        add("overstatement-value", call("ecp-overstatement-value", *args), overstatement_value(*args))
    for _ in range(15):
        p, uu = u(0, 1), u(0, 1)
        add("detected", call("ecp-detected?", p, uu), uu < p)
    add("detected-tie", call("ecp-detected?", 0.5, 0.5), False)
    for _ in range(30):
        args = (u(0, 1), R.random() < 0.5, u(0, 1), u(0, 0.5))
        add("reputation-update", call("ecp-reputation-update", *args), reputation_update(*args))
    for _ in range(15):
        pa, pb = round(u(0.5, 3), 2), round(u(0.5, 3), 2)
        bel = [pa, pb]
        add("belief-new", call("ecp-belief-new", pa, pb), bel)
        h = R.random() < 0.5
        add("belief-update", call("ecp-belief-update", bel, h), [bel[0] + 1, bel[1]] if h else [bel[0], bel[1] + 1])
        keep = u(0, 1)
        add("belief-fade", call("ecp-belief-fade", bel, keep), [bel[0] * keep, bel[1] * keep])
        add("belief-honest", call("ecp-belief-honest", bel), belief_honest(bel))
    for _ in range(20):
        vs = [round(u(-5, 5), 1) for _ in range(R.randint(1, 8))]
        add("best-index", call("ecp-best-index", vs), best_index(vs))
    add("best-index-tie", call("ecp-best-index", [1.0, 3.0, 3.0, 2.0]), 1)
    # 2
    for _ in range(25):
        n = R.randint(1, 9)
        vs = [u(0, 100) for _ in range(n)]
        ws = [u(0, 3) for _ in range(n)]
        add("weighted-mean", call("ecp-weighted-mean", vs, ws), weighted_mean(vs, ws))
        th = u(0, 100)
        add("share-at-least", call("ecp-share-at-least", vs, th), share_at_least(vs, th))
        add("gate", call("ecp-gate", vs, th), [1 if v >= th else 0 for v in vs])
        amt, st, ref = u(0, 50), u(-10, 150), u(1, 100)
        add("scale-by-partner", call("ecp-scale-by-partner", amt, st, ref), scale_by_partner(amt, st, ref))
    add("weighted-mean-zero", call("ecp-weighted-mean", [1.0, 2.0], [0, 0]), 0)
    add("share-at-least-empty", call("ecp-share-at-least", [], 1.0), 0)
    # 3
    for _ in range(20):
        t, r = u(-20, 20), u(-20, 40)
        for basis in ("true", "reported"):
            rec = payoff_record(t, r, basis)
            add("payoff-record", call("ecp-payoff-record", t, r, basis), rec)
        rec = payoff_record(t, r, "reported")
        add("learned-payoff", f"(ecp-learned-payoff {nl(rec)})", rec[2])
        add("payoff-gap", f"(ecp-payoff-gap {nl(rec)})", r - t)
    recs = [payoff_record(u(-5, 5), u(-5, 9), "true") for _ in range(12)]
    add("total-gap", call("ecp-total-gap", recs), total([x[1] - x[0] for x in recs]))
    for _ in range(15):
        x, base = u(-50, 50), u(1, 200)
        add("percent-of", call("ecp-percent-of", x, base), 100 * x / base)
    xs = [u(-1, 1) for _ in range(30)]
    add("sum", call("ecp-sum", xs), total(xs))
    add("sum-empty", call("ecp-sum", []), 0)
    # 4
    params = {"delta-p": 0.2, "q": 0.02, "c-s": 0.35, "c-r": 0.35, "tau": 3, "a-init": 1, "y-init": 1,
              "a-entry-share": 0.1, "b": 0.2, "rho": 0.97, "theta": 1, "eta-loc": 1.25, "eta-glob": 0.75}
    for k, v in params.items():
        add("bat-parameter", call("ecp-bat-parameter", k), v)
    for _ in range(30):
        m = R.randint(1, 5)
        qs = [u(0, 1) for _ in range(m)]
        us = [u(0.8, 1.2) for _ in range(m)]
        ys = [u(0, 5) for _ in range(m)]
        ye = u(0, 5)
        add("bat-costs", call("ecp-bat-costs", 0.35, 0.35, qs, us, ys, ye), bat_costs(0.35, 0.35, qs, us, ys, ye))
    for _ in range(30):
        pr, paid, cost = u(0.8, 1.2), u(0, 5), u(0, 5)
        add("bat-profit", call("ecp-bat-profit", pr, paid, cost), pr * paid - cost)
        a, pf = u(0.05, 3), u(-2, 2)
        add("bat-net-worth", call("ecp-bat-net-worth", a, pf, 0.97), 0.97 * a + pf)
        add("bat-bankrupt", call("ecp-bat-bankrupt?", pf, a, 0.2), bat_bankrupt(pf, a, 0.2))
        add("bat-critical-price", call("ecp-bat-critical-price", a, cost, paid + 0.01, 0.2), bat_critical_price(a, cost, paid + 0.01, 0.2))
        us_ = u(0.3, 1.7)
        add("bat-probability", call("ecp-bat-bankruptcy-probability", us_, 0.2), bat_probability(us_, 0.2))
    add("bat-bankrupt-nonpositive", call("ecp-bat-bankrupt?", 5.0, 0, 0.2), True)
    add("bat-bankrupt-boundary", call("ecp-bat-bankrupt?", -0.2, 1, 0.2), False)
    add("bat-adaptive", call("ecp-bat-critical-price-adaptive", 0.35, 0.35, 0.2, 1), (0.35 - 0.2 / 1) + 0.35)
    for _ in range(10):
        cs, cr, b, th = u(0.1, 0.5), u(0.1, 0.5), u(0.05, 0.5), u(0.5, 2)
        add("bat-adaptive", call("ecp-bat-critical-price-adaptive", cs, cr, b, th), (cr - b / th) + cs)
    failures = 0
    cascades = 0
    for c in range(40):
        m = R.randint(2, 4)
        per = R.randint(2, 6)
        levels, flows = [], []
        by_level = []
        idx = 0
        for lv in range(1, m + 1):
            by_level.append(list(range(idx, idx + per)))
            levels += [lv] * per
            idx += per
        n = idx
        for lv in range(1, m + 1):
            for i in by_level[lv - 1]:
                if lv == m:
                    flows.append([[-1, u(0.2, 1.5)]])
                else:
                    cs_ = R.sample(by_level[lv], R.randint(1, min(3, per)))
                    flows.append([[j, u(0.1, 1.2)] for j in sorted(cs_)])
        a = [u(0.05, 1.5) for _ in range(n)]
        pr = [u(0.8, 1.2) for _ in range(n)]
        own = [u(0.05, 0.6) for _ in range(n)]
        b = 0.2
        res = bat_chain(a, pr, flows, levels, own, 0.35, b)
        nf = sum(1 for r in res if r[4])
        failures += nf
        # a failure above a firm that would not fail alone is propagation
        alone = bat_chain(a, pr, [[[-1, x[1]] for x in f] for f in flows], levels, own, 0.35, b)
        cascades += sum(1 for r, s in zip(res, alone) if r[4] and not s[4])
        expr = call("ecp-bat-chain", a, pr, flows, levels, own, 0.35, b)
        add("bat-chain", expr, res)
        add("bat-next-net-worths", f"(ecp-bat-next-net-worths {nl(a)} {call('ecp-bat-chain', a, pr, flows, levels, own, 0.35, b)} 0.97)",
            [0.97 * a[i] + res[i][3] for i in range(n)])
        add("bat-failures", f"(ecp-bat-failures {call('ecp-bat-chain', a, pr, flows, levels, own, 0.35, b)})", nf)
    # 5
    for _ in range(30):
        qn, k, r, h = u(0.5, 3), u(0, 50), u(1.01, 1.2), round(u(0, 0.3), 2)
        lim = km_limit(qn, k, r, h)
        add("km-limit", call("ecp-km-limit", qn, k, r, h), lim)
        for b in (lim, lim * 1.01, lim * 0.5):
            add("km-allows", call("ecp-km-allows?", b, r, qn, k, h), r * b <= (1 - h) * qn * k)
        uu = u(0, 2)
        add("km-price-capitalized", call("ecp-km-price-capitalized", uu, r), (r / (r - 1)) * uu)
        q = u(0.5, 3)
        add("km-user-cost", call("ecp-km-user-cost", q, qn, r), q - qn / r)
        a_, kp, bp = u(0, 1), u(0, 40), u(0, 30)
        add("km-demand", call("ecp-km-demand", a_, q, q / 2, r, kp, bp), km_demand(a_, q, q / 2, r, kp, bp))
        eta = u(0.1, 5)
        add("km-persistence", call("ecp-km-persistence", eta, r), km_persistence(eta, r))
        d = u(-0.1, 0.1)
        add("km-response", call("ecp-km-response", d, eta, r), km_response(d, eta, r))
    for k, v in {"car-star": 0.12, "recovery": 0.5, "lqlim": 0.4}.items():
        add("arslan-parameter", call("ecp-arslan-parameter", k), v)
    for _ in range(25):
        cap, loans = u(1, 100), u(0, 700)
        add("car-capacity", call("ecp-car-capacity", cap, loans, 0.12), cap / 0.12 - loans)
        caps = [u(-50, 400) for _ in range(R.randint(1, 5))]
        outside = u(0, 800)
        add("lending-pool", call("ecp-lending-pool", caps, outside), lending_pool(caps, outside))
        tg, ce, dbt, due = u(0, 50), u(0, 60), u(0, 40), u(0, 20)
        add("credit-request", call("ecp-credit-request", tg, ce, dbt, due), credit_request(tg, ce, dbt, due))
        reqs = [u(0, 30) for _ in range(R.randint(1, 6))]
        pool = u(0, 120)
        add("pro-rata", call("ecp-pro-rata", reqs, pool), pro_rata(reqs, pool))
        ex, rr = u(0, 100), u(0, 1)
        add("loss-given-default", call("ecp-loss-given-default", ex, rr), (1 - rr) * ex)
    add("pro-rata-empty", call("ecp-pro-rata", [], 5.0), [])
    return cases, failures, cascades


def main():
    cases, failures, cascades = make_cases()
    path = pathlib.Path(__file__).with_name("cases.tsv")
    with open(path, "w", newline="\n") as f:
        for cid, expr, exp in cases:
            f.write(cid + "\t" + expr + "\t" + ",".join(fmt(v) for v in exp) + "\n")
    print(f"{len(cases)} cases; chains: {failures} failed firms, {cascades} failures caused by a customer's failure")


if __name__ == "__main__":
    main()
