"""For a selfish player at position P (0 to 4) among random players, the investments of irrigation-gabm
and of this model at each canal level the games met, and the levels where the single answer differs.
Needs GABM_MODEL (the path of irrigation-gabm.nlogox).

    python compare/selfish_levels.py P [games]
"""
import collections
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from gabm_run import gabm_games  # noqa: E402
from my_run import my_games  # noqa: E402

DECAY = 25  # the canal loses 25 between rounds


def table(games, p):
    t = collections.defaultdict(collections.Counter)
    for x in games:
        for r in range(1, 10):
            level = max(0, x[r - 1]["infra"] - DECAY)  # the level the player faced in round r + 1
            t[level][x[r]["inv"][p]] += 1
    return t


def main():
    p = int(sys.argv[1])
    n = int(sys.argv[2]) if len(sys.argv) > 2 else 600
    types = ["random"] * 5
    types[p] = "selfish"
    lineup = " ".join(types)
    th = table(gabm_games("x", "global", n, seed=100, player_types=lineup, vision="treatment"), p)
    mi = table(my_games("custom", "full", n, seed=7, extra={"player-types": lineup}), p)
    bad = 0
    for level in sorted(set(th) & set(mi)):
        a, b = th[level], mi[level]
        if sum(a.values()) >= 4 and sum(b.values()) >= 4:
            ma, mb = a.most_common(1)[0][0], b.most_common(1)[0][0]
            if (len(a) == 1 and len(b) == 1 and ma != mb) or (len(a) == 1) != (len(b) == 1):
                bad += 1
                print("level", level, "gabm", dict(a), "mine", dict(b))
    print("position", p, "levels with a different single answer:", bad)


main()
