"""Try readings of an ambiguous rule: for each variant (a list of text replacements in
src/code.nls), build the model, play games of one scenario, and print per-round means of the chosen
cells next to the irrigation GABM model's (run once, as a black box). Restores the code after.

    python compare/try_variants.py VARIANTS.py SCENARIO TREATMENT [games]

VARIANTS.py holds a Python list of (name, [(old, new), ...]).
"""
import os
import statistics as st
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import compare_rules as c  # noqa: E402
from gabm_run import gabm_games  # noqa: E402
from my_run import my_games  # noqa: E402

CODE = os.path.join(HERE, "..", "src", "code.nls")
GNAME = {"cc": "conditionalcooperation", "sv": "social-values"}
MSG = {"full": "global", "limited": "local"}


def summ(g):
    n = len(g)
    mean = lambda f: [round(st.mean(f(x[i]) for x in g), 2) for i in range(10)]  # noqa: E731
    return {
        "infra": mean(lambda r: r["infra"]),
        "invA": mean(lambda r: r["inv"][0]), "invC": mean(lambda r: r["inv"][2]), "invE": mean(lambda r: r["inv"][4]),
        "tokA": mean(lambda r: r["harvest"][0]), "tokC": mean(lambda r: r["harvest"][2]), "tokE": mean(lambda r: r["harvest"][4]),
        "giniI": mean(lambda r: r["gini_inv"]), "giniT": mean(lambda r: r["gini_ext"]),
    }


def score(a, b):
    """Sum over the printed series of the mean absolute difference (a quick distance)."""
    return sum(st.mean(abs(x - y) for x, y in zip(a[k], b[k])) for k in a)


def main():
    variants = eval(open(sys.argv[1]).read())
    sc, tr = sys.argv[2], sys.argv[3]
    n = int(sys.argv[4]) if len(sys.argv) > 4 else 400
    base = open(CODE, encoding="utf-8", newline="").read()
    extra_g = dict(c.APPENDIX, Treatment={"full": "Fullcommunication", "limited": "Limitedcommunication"}[tr])
    theirs = summ(gabm_games(GNAME[sc], MSG[tr], n, seed=9000, extra=extra_g, vision="treatment"))
    for k, v in theirs.items():
        print("gabm", k, v)
    try:
        for name, edits in variants:
            s = base
            for old, new in edits:
                assert old in s, (name, old)
                s = s.replace(old, new)
            open(CODE, "w", encoding="utf-8", newline="").write(s)
            subprocess.run([sys.executable, os.path.join(HERE, "..", "tools", "build_model.py")], capture_output=True)
            mine = summ(my_games(sc, tr, n, seed=77, extra={"calibration": "appendix, corrected (2017 archive)"}))
            print(f"--- {name}: distance {score(mine, theirs):.2f}")
            for k in ("infra", "invA", "invE", "tokE", "giniI"):
                print("  ", k, mine[k])
            sys.stdout.flush()
    finally:
        open(CODE, "w", encoding="utf-8", newline="").write(base)
        subprocess.run([sys.executable, os.path.join(HERE, "..", "tools", "build_model.py")], capture_output=True)


main()
