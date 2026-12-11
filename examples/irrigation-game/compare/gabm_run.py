"""Run the irrigation GABM model (a separate program, GPL-3.0) headless through its documented
interface only: its settings, and the reporters its README names (`efficiency`, `inv-list`,
`harvest-list`, `gini-inv`, `gini-ext`) reported every step. Nothing of its code is read.

    from gabm_run import gabm_games
    games = gabm_games("selfish", "global", n_games=1, seed=1)

Returns, per game, a list of rounds: {"infra", "inv", "harvest", "gini_inv", "gini_ext"}.
"""
import csv
import os
import sys
import tempfile
from xml.sax.saxutils import escape, quoteattr

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "tools"))
import nlrun  # noqa: E402
from batch import literal, parse_nl  # noqa: E402

GABM = os.environ.get("GABM_MODEL", "")  # the path of irrigation-gabm.nlogox (a separate GPL-3.0 program)
METRICS = ["efficiency", "inv-list", "harvest-list", "gini-inv", "gini-ext"]


def gabm_games(scenario, messaging, n_games=1, seed=1, rounds=10, extra=None, player_types=None, workdir=None, vision=None):
    workdir = workdir or tempfile.mkdtemp(prefix="gabm_")
    consts = {"scenario": scenario, "messaging-mode": messaging, "num-rounds": rounds, "num-players": 5}
    if player_types:
        consts["scenario"] = "custom"
        consts["player-types"] = player_types
    if vision:
        consts["vision"] = vision
    consts.update(extra or {})
    cs = "\n".join(
        f'    <enumeratedValueSet variable={quoteattr(k)}><value value={quoteattr(literal(v))}></value></enumeratedValueSet>'
        for k, v in consts.items()
    )
    ms = "\n".join(f"    <metric>{escape(m)}</metric>" for m in METRICS)
    xml = (
        '<?xml version="1.0" encoding="utf-8"?>\n<experiments>\n'
        f'  <experiment name="g" repetitions="{n_games}" sequentialRunOrder="true" runMetricsEveryStep="true">\n'
        f"  <setup>random-seed ({seed} + behaviorspace-run-number) setup</setup>\n  <go>go</go>\n  <exitCondition>ticks &gt;= {rounds}</exitCondition>\n"
        f"  <metrics>\n{ms}\n  </metrics>\n  <constants>\n{cs}\n  </constants>\n  </experiment>\n</experiments>\n"
    )
    setup = os.path.join(workdir, "g.xml")
    table = os.path.join(workdir, "g.csv")
    with open(setup, "w", encoding="utf-8") as f:
        f.write(xml)
    r = nlrun.run(GABM, "g", table, setup, timeout=7200)
    if r.returncode != 0 or not os.path.exists(table):
        raise RuntimeError(r.stdout[-2000:] + r.stderr[-2000:])
    with open(table, encoding="utf-8", newline="") as fh:
        rows = list(csv.reader(fh))
    # find the header row (the one that starts with "[run number]")
    h = next(i for i, row in enumerate(rows) if row and row[0] == "[run number]")
    hdr = rows[h]
    idx = {name: hdr.index(name) for name in METRICS + ["[run number]", "[step]"]}
    games = {}
    for row in rows[h + 1:]:
        if not row or not row[0].isdigit():
            continue
        g = int(row[idx["[run number]"]])
        step = int(row[idx["[step]"]])
        if step == 0:
            continue
        games.setdefault(g, []).append({
            "step": step,
            "infra": parse_nl(row[idx["efficiency"]]),
            "inv": parse_nl(row[idx["inv-list"]]),
            "harvest": parse_nl(row[idx["harvest-list"]]),
            "gini_inv": parse_nl(row[idx["gini-inv"]]),
            "gini_ext": parse_nl(row[idx["gini-ext"]]),
        })
    return [games[g] for g in sorted(games)]


if __name__ == "__main__":
    for rnd in gabm_games(sys.argv[1] if len(sys.argv) > 1 else "selfish", "global")[0]:
        print(rnd)
