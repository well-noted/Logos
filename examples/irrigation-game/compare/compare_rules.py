"""Compare this model with the irrigation GABM model, two separate programs, on the same
settings. Deterministic players (selfish, cooperative) must agree exactly, game by game; players
whose random draws differ in order between the two programs (random, mixed, conditional
cooperation, social values) must agree statistically over many games: every cell of the
per-round, per-position means within a few standard errors of the difference.

    python compare/compare_rules.py [games] [rows]

`rows` is a comma list of scenario names to run (default: all). Writes compare/results.md.
Needs NetLogo 7.0.4 and the irrigation GABM model (GABM_MODEL).
"""
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, "..", "tools"))
from gabm_run import gabm_games  # noqa: E402
from my_run import my_games  # noqa: E402

# The calibrated values of the corrected appendix of the original's archive, given to the GABM
# model as its documented settings.
APPENDIX = {"mean-expC": 0.19, "stdev-random": 0.39, "gammawatercol": 7.1, "lambda": 0.71, "comlimscore": 0.17,
            "lambda-ext": 0.55, "lambda-inv": 0.96, "alpha": 0.98, "beta": 0.79, "mu": 0.72, "umin": 15.5, "psat": 0.21}

TREAT = (("full", "global"), ("limited", "local"))


def cells(game_rounds):
    out = {}
    for r, rd in enumerate(game_rounds):
        out[("infra", r)] = rd["infra"]
        out[("gini_inv", r)] = rd["gini_inv"]
        out[("gini_tok", r)] = rd["gini_ext"]
        for p in range(5):
            out[(f"inv{p}", r)] = rd["inv"][p]
            out[(f"tok{p}", r)] = rd["harvest"][p]
    return out


def exact(sc_m, sc_g, treatment, messaging):
    a = cells(my_games(sc_m, treatment, 1, seed=3)[0])
    b = cells(gabm_games(sc_g, messaging, 1, seed=3, vision="treatment")[0])
    assert a.keys() == b.keys()
    return max(abs(a[k] - b[k]) for k in a)


def welch(xs, ys):
    nx, ny = len(xs), len(ys)
    mx, my = sum(xs) / nx, sum(ys) / ny
    vx = sum((v - mx) ** 2 for v in xs) / (nx - 1)
    vy = sum((v - my) ** 2 for v in ys) / (ny - 1)
    se = math.sqrt(vx / nx + vy / ny)
    if se == 0:
        return 0.0 if abs(mx - my) < 1e-9 else float("inf")
    return (mx - my) / se


def statistical(sc_m, sc_g, treatment, messaging, n, extra_m=None, extra_g=None):
    mine = [cells(g) for g in my_games(sc_m, treatment, n, seed=5, extra=extra_m)]
    theirs = [cells(g) for g in gabm_games(sc_g, messaging, n, seed=5000, extra=extra_g, vision="treatment")]
    zs = [(k, welch([g[k] for g in mine], [g[k] for g in theirs])) for k in mine[0]]
    worst = max(zs, key=lambda t: abs(t[1]))
    return len(zs), worst, sum(1 for _, z in zs if abs(z) > 3)


def main():
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 1000
    only = set(sys.argv[2].split(",")) if len(sys.argv) > 2 else None
    lines = ["# Comparison with the irrigation GABM model", "",
             f"Two separate programs, NetLogo 7.0.4. Deterministic rows: one game, every number, per round and position. "
             f"Statistical rows: {n} games each; the largest |z| of the per-round, per-position means (the difference over its "
             "standard error) over all cells, and how many cells exceed 3 (by chance, about 1 in 400).", "",
             "| Players | Treatment | Check | Result |", "|---|---|---|---|"]

    def want(name):
        return only is None or name in only

    for sc in ("selfish", "cooperative"):
        for tr, msg in TREAT:
            if want(sc):
                w = exact(sc, sc, tr, msg)
                lines.append(f"| {sc} | {tr} | exact, one game | largest difference {w:g} |")
                print(lines[-1], flush=True)
    for sc_m, sc_g in (("random", "random"), ("mixed", "mix"), ("cc", "conditionalcooperation"), ("sv", "social-values")):
        for tr, msg in TREAT:
            if not want(sc_m):
                continue
            ex_m = ex_g = None
            if sc_m == "mixed":
                label, ps, pr = {"full": ("full communication", 0.07, 0.06), "limited": ("limited communication", 0.04, 0.53)}[tr]
                ex_m, ex_g = {"mix-shares": label}, {"shareselfish": ps, "sharerandom": pr}
            if sc_m in ("cc", "sv"):
                # the corrected parameters of the original's archive, which both programs default to
                ex_m = {"calibration": "appendix, corrected (2017 archive)"}
                ex_g = APPENDIX
            c, worst, over = statistical(sc_m, sc_g, tr, msg, n, ex_m, ex_g)
            lines.append(f"| {sc_m} | {tr} | {c} cells | worst |z| = {abs(worst[1]):.2f} ({worst[0][0]}, round {worst[0][1] + 1}); {over} above 3 |")
            print(lines[-1], flush=True)
    if only is None:
        with open(os.path.join(HERE, "results.md"), "w", encoding="utf-8", newline="\n") as f:
            f.write("\n".join(lines) + "\n")


if __name__ == "__main__":
    main()
