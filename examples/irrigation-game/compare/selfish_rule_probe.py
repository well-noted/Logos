"""The paper does not say how a selfish player breaks ties or whether it weighs the cost of its
own tokens. Probe the irrigation GABM model as a black box: one selfish player at the head
among random players sees many different canal levels; compare each of its observed
investments with three readings of the paper's sentence "invests only if the investment leads
to more earnings from extraction".
"""
import sys
import os

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, "..", "tests"))
import reference as ref  # noqa: E402
from gabm_run import gabm_games  # noqa: E402


def water_selfish_head(supply):
    # a selfish head player: the gate open until 500 units
    w = 0
    for _ in range(50):
        if w < 500:
            w += min(25, supply)
    return w


def candidates(level):
    rows = []
    for x in range(11):
        s = min(30, ref.delivery(min(100, level + x)))
        w = water_selfish_head(s)
        rows.append((x, ref.tokens(w)))
    return rows


def rules(level):
    rows = candidates(level)
    net = [(10 - x + t, x, t) for x, t in rows]
    best = max(n for n, _, _ in net)
    r1 = min(x for n, x, _ in net if n == best)
    r2 = max(x for n, x, _ in net if n == best)
    top = max(t for _, t in rows)
    r3 = 0 if top == rows[0][1] else min(x for x, t in rows if t == top)
    return r1, r2, r3


if __name__ == "__main__":
    games = gabm_games("selfish", "global", n_games=int(sys.argv[1]) if len(sys.argv) > 1 else 100, seed=11,
                       player_types="selfish random random random random")
    hits = [0, 0, 0]
    total = 0
    shown = 0
    for g in games:
        prev_after = None
        for rnd in g:
            after = rnd["infra"]
            invs = rnd["inv"]
            before = 75 if prev_after is None else max(0, prev_after - 25)
            prev_after = after
            # the head's decision sees the level before anyone invests
            obs = invs[0]
            rs = rules(before)
            total += 1
            for i in range(3):
                hits[i] += (rs[i] == obs)
            if len(set(rs)) > 1 and shown < 8:
                shown += 1
                print("level", before, "observed", obs, "rules", rs)
    print("rounds", total, "matches: min-x tie", hits[0], "max-x tie", hits[1], "extraction only", hits[2])
