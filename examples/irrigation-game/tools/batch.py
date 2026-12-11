"""Run the model's batch (many games) with given settings, headless, and return its means.

    from batch import run_batch
    r = run_batch(model, {"scenario": "cooperative", "coop-rounding": "up"})

Each call writes a one-experiment setup file, runs NetLogo and reads the last row of the table.
Values are passed as NetLogo literals: strings are quoted here.
"""
import csv
import os
import re
import tempfile
from xml.sax.saxutils import escape, quoteattr

import nlrun

METRICS = ["mean-infra", "mean-inv", "mean-water", "mean-tokens", "mean-gini-inv", "mean-gini-tok", "mean-total-earn"]


def literal(v):
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, (int, float)):
        return repr(v)
    return '"' + str(v) + '"'


def parse_nl(text):
    """A NetLogo list literal, nested, to Python lists of floats."""
    tokens = re.findall(r"\[|\]|[^\s\[\]]+", text)
    pos = 0

    def parse():
        nonlocal pos
        if tokens[pos] == "[":
            pos += 1
            out = []
            while tokens[pos] != "]":
                out.append(parse())
            pos += 1
            return out
        t = tokens[pos]
        pos += 1
        return float(t)

    return parse()


def run_batch(model, params, games=1000, seed=42, workdir=None, tag="b", metrics=METRICS, timeout=7200, env=None):
    workdir = workdir or tempfile.mkdtemp(prefix="hohb_")
    p = dict(params)
    p.setdefault("batch-games", games)
    p.setdefault("seed", seed)
    p.setdefault("show-view?", False)
    consts = "\n".join(
        f'    <enumeratedValueSet variable={quoteattr(k)}><value value={quoteattr(literal(v))}></value></enumeratedValueSet>'
        for k, v in p.items()
    )
    ms = "\n".join(f"    <metric>{escape(m)}</metric>" for m in metrics)
    xml = (
        '<?xml version="1.0" encoding="utf-8"?>\n<experiments>\n'
        f'  <experiment name="{tag}" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false">\n'
        f"  <setup>{nlrun.wrap_setup('setup')}</setup>\n  <go>{nlrun.wrap_go('run-batch')}</go>\n  <exitCondition>b-games &gt; 0</exitCondition>\n"
        f"  <metrics>\n{ms}\n  </metrics>\n  <constants>\n{consts}\n  </constants>\n  </experiment>\n</experiments>\n"
    )
    setup = os.path.join(workdir, f"{tag}.xml")
    table = os.path.join(workdir, f"{tag}.csv")
    with open(setup, "w", encoding="utf-8") as f:
        f.write(xml)
    r = nlrun.run(model, tag, table, setup, timeout=timeout, env=env)
    # one go call plays the whole batch, so there are no per-step ticks to check
    why = nlrun.failure(r, table, check_ticks=False)
    if why:
        raise RuntimeError(why + "\n" + r.stdout[-1500:] + r.stderr[-1500:])
    with open(table, encoding="utf-8", newline="") as fh:
        rows = list(csv.reader(fh))
    hdr, last = rows[-2], rows[-1]
    d = dict(zip(hdr, last))
    return {m: parse_nl(d[m]) for m in metrics}
