"""A social-values player at E among four deterministic players, in each program (as try_lineups.py does
for conditional cooperation): E's investment by round, as a mean and as a histogram of its first rounds.

    python compare/sv_probe.py [games] [full|limited] [others]     others: selfish (default) or cooperative
"""
import collections
import os
import statistics as st
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import compare_rules as c  # noqa: E402
from gabm_run import gabm_games  # noqa: E402
from my_run import my_games  # noqa: E402


def hist(g, rnd):
    h = collections.Counter(x[rnd]["inv"][4] for x in g)
    return [round(h.get(k, 0) / len(g), 2) for k in range(11)]


def main():
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 300
    tr = sys.argv[2] if len(sys.argv) > 2 else "full"
    other = sys.argv[3] if len(sys.argv) > 3 else "selfish"
    msg = {"full": "global", "limited": "local"}[tr]
    trg = {"full": "Fullcommunication", "limited": "Limitedcommunication"}[tr]
    lu = " ".join([other] * 4)
    theirs = gabm_games("x", msg, n, seed=100, extra=dict(c.APPENDIX, Treatment=trg),
                        player_types=lu + " social-values", vision="treatment")
    mine = my_games("custom", tr, n, seed=7, extra={"player-types": lu + " sv", "calibration": "appendix, corrected (2017 archive)"})
    for name, g in (("gabm", theirs), ("mine", mine)):
        print(name, "E inv by round", [round(st.mean(x[r]["inv"][4] for x in g), 2) for r in range(10)])
        print(name, "E tok by round", [round(st.mean(x[r]["harvest"][4] for x in g), 2) for r in range(10)])
        for r in range(0, 10, 1):
            print(name, f"round {r + 1} histogram of E's investment 0..10", hist(g, r))


main()
