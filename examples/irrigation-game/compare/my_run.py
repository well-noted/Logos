"""This model's games one at a time, in the same form as gabm_run.gabm_games, so the two can be
compared cell by cell with a two-sample test."""
import csv
import os
import sys
import tempfile
from xml.sax.saxutils import escape, quoteattr

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "tools"))
import nlrun  # noqa: E402
from batch import literal, parse_nl  # noqa: E402

MODEL = os.environ.get("MY_MODEL") or os.path.abspath(os.path.join(HERE, "..", "irrigation-game.nlogox"))
METRICS = ["round-infra", "round-inv", "round-tokens", "round-gini-inv", "round-gini-tok"]


def my_games(scenario, treatment, n_games=1, seed=1, rounds=10, extra=None, workdir=None):
    workdir = workdir or tempfile.mkdtemp(prefix="mine_")
    consts = {"scenario": scenario, "treatment": treatment, "num-rounds": rounds, "show-view?": False}
    consts.update(extra or {})
    cs = "\n".join(
        f'    <enumeratedValueSet variable={quoteattr(k)}><value value={quoteattr(literal(v))}></value></enumeratedValueSet>'
        for k, v in consts.items()
    )
    ms = "\n".join(f"    <metric>{escape(m)}</metric>" for m in METRICS)
    xml = (
        '<?xml version="1.0" encoding="utf-8"?>\n<experiments>\n'
        f'  <experiment name="m" repetitions="{n_games}" sequentialRunOrder="true" runMetricsEveryStep="true">\n'
        f"  <setup>set seed ({seed} + behaviorspace-run-number) setup</setup>\n  <go>go</go>\n  <exitCondition>game-over?</exitCondition>\n"
        f"  <metrics>\n{ms}\n  </metrics>\n  <constants>\n{cs}\n  </constants>\n  </experiment>\n</experiments>\n"
    )
    setup = os.path.join(workdir, "m.xml")
    table = os.path.join(workdir, "m.csv")
    with open(setup, "w", encoding="utf-8") as f:
        f.write(xml)
    r = nlrun.run(MODEL, "m", table, setup, timeout=7200)
    if r.returncode != 0 or not os.path.exists(table):
        raise RuntimeError(r.stdout[-2000:] + r.stderr[-2000:])
    with open(table, encoding="utf-8", newline="") as fh:
        rows = list(csv.reader(fh))
    h = next(i for i, row in enumerate(rows) if row and row[0] == "[run number]")
    hdr = rows[h]
    idx = {name: hdr.index(name) for name in METRICS + ["[run number]", "[step]"]}
    games = {}
    for row in rows[h + 1:]:
        if not row or not row[0].isdigit():
            continue
        step = int(row[idx["[step]"]])
        if step == 0:
            continue
        games.setdefault(int(row[idx["[run number]"]]), []).append({
            "step": step,
            "infra": parse_nl(row[idx["round-infra"]]),
            "inv": parse_nl(row[idx["round-inv"]]),
            "harvest": parse_nl(row[idx["round-tokens"]]),
            "gini_inv": parse_nl(row[idx["round-gini-inv"]]),
            "gini_ext": parse_nl(row[idx["round-gini-tok"]]),
        })
    return [games[g] for g in sorted(games)]
