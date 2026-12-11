"""Run a model headless once with given setup and go commands and metrics; print the metrics.

    python tools/nlquick.py MODEL.nlogox TICKS "SETUP" "GO" METRIC [METRIC ...] [--set var=value ...]

A helper for checks and debugging (NetLogo 7.0.4 through tools/nlrun.py). Settings not given keep the model's
widget defaults.
"""
import csv
import pathlib
import sys
import tempfile
from xml.sax.saxutils import escape

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import nlrun  # noqa: E402

csv.field_size_limit(1 << 30)


def value(v):
    if v in ("true", "false"):
        return v
    try:
        float(v)
        return v
    except ValueError:
        return f"&quot;{v}&quot;"


def run(model, ticks, setup, go, metrics, settings=None, timeout=1800):
    settings = settings or {}
    cs = "".join(f'<enumeratedValueSet variable="{k}"><value value="{value(v)}"/></enumeratedValueSet>'
                 for k, v in settings.items())
    ms = "".join(f"<metric>{escape(m)}</metric>" for m in metrics)
    xml = ('<?xml version="1.0" encoding="utf-8"?><experiments><experiment name="quick" repetitions="1" '
           f'sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="{ticks}"><setup>{escape(setup)}</setup>'
           f"<go>{escape(go)}</go><metrics>{ms}</metrics><constants>{cs}</constants></experiment></experiments>")
    with tempfile.TemporaryDirectory() as tmp:
        t = pathlib.Path(tmp)
        (t / "s.xml").write_text(xml, encoding="utf-8")
        r = nlrun.run(str(pathlib.Path(model).resolve()), "quick", str(t / "out.csv"), str(t / "s.xml"),
                      timeout=timeout)
        if r.returncode != 0 or not (t / "out.csv").exists():
            raise RuntimeError(f"NetLogo failed\n{r.stdout[-3000:]}\n{r.stderr[-3000:]}")
        rows = list(csv.reader(open(t / "out.csv", encoding="utf-8", newline="")))
        h = next(i for i, x in enumerate(rows) if x and x[0] == "[run number]")
        if len(rows) <= h + 1:
            raise RuntimeError(f"no results\n{r.stdout[-3000:]}\n{r.stderr[-3000:]}")
        hdr = rows[h]
        return {m: rows[-1][hdr.index(m)] for m in metrics}


if __name__ == "__main__":
    args = sys.argv[1:]
    settings = {}
    if "--set" in args:
        i = args.index("--set")
        settings = dict(a.split("=", 1) for a in args[i + 1:])
        args = args[:i]
    model, ticks, setup, go, *metrics = args
    for k, v in run(model, int(ticks), setup, go, metrics, settings, timeout=600).items():
        print(k, "=", v[:3000])
