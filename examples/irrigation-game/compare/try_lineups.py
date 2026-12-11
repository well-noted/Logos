"""Like try_variants.py, but on controlled line-ups: four deterministic players and one
conditional-cooperation player at E, so that E's decisions show its expectation directly.

    python compare/try_lineups.py VARIANTS.py [games]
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
LINEUPS = ["cooperative cooperative cooperative cooperative", "selfish selfish selfish selfish"]


def summ(g):
    f = lambda fn: [round(st.mean(fn(x[i]) for x in g), 2) for i in range(10)]  # noqa: E731
    return {"E inv": f(lambda r: r["inv"][4]), "infra": f(lambda r: r["infra"]), "E tok": f(lambda r: r["harvest"][4])}


def dist(a, b):
    return sum(st.mean(abs(x - y) for x, y in zip(a[k], b[k])) for k in a)


def main():
    variants = eval(open(sys.argv[1]).read())
    n = int(sys.argv[2]) if len(sys.argv) > 2 else 300
    tr = sys.argv[3] if len(sys.argv) > 3 else "full"
    msg = {"full": "global", "limited": "local"}[tr]
    trg = {"full": "Fullcommunication", "limited": "Limitedcommunication"}[tr]
    base = open(CODE, encoding="utf-8", newline="").read()
    theirs = {}
    for lu in LINEUPS:
        g = gabm_games("x", msg, n, seed=100, extra=dict(c.APPENDIX, Treatment=trg),
                       player_types=lu + " conditionalcooperation", vision="treatment")
        theirs[lu] = summ(g)
        print("gabm", lu.split()[0], theirs[lu])
    try:
        for name, edits in variants:
            s = base
            for old, new in edits:
                assert old in s, (name, old)
                s = s.replace(old, new)
            open(CODE, "w", encoding="utf-8", newline="").write(s)
            subprocess.run([sys.executable, os.path.join(HERE, "..", "tools", "build_model.py")], capture_output=True)
            total = 0
            print("---", name)
            for lu in LINEUPS:
                m = summ(my_games("custom", tr, n, seed=7, extra={"player-types": lu + " cc", "calibration": "appendix, corrected (2017 archive)"}))
                d = dist(m, theirs[lu])
                total += d
                print(f"   {lu.split()[0]:12} distance {d:.2f}  E inv {m['E inv']}")
            print(f"   total distance {total:.2f}")
            sys.stdout.flush()
    finally:
        open(CODE, "w", encoding="utf-8", newline="").write(base)
        subprocess.run([sys.executable, os.path.join(HERE, "..", "tools", "build_model.py")], capture_output=True)


main()
