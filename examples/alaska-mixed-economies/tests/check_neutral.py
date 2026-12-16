"""Check that watching a model doesn't change it: its monitor and plot reporters must not draw from the
random-number generator.

    python tests/check_neutral.py MODEL.nlogox TICKS SEED [variable=value ...] [--state REPORTER] [--each]

Runs the model headless (NetLogo 7.0.4) twice from the same seed, one run after the other:

- plain: `go` each tick;
- watched: `go`, then every monitor's reporter and every plot pen's update code, read from the model file.
  This is what the GUI (or Logos) does when it shows the monitors and plots.

At the end each run reports the generator probe `(list random-float 1 random-float 1 random 1000000)`, plus the
reporter given with --state if any. The two runs must be identical. Prints both and exits 1 if they differ.
With --each, it also runs one watched run per reporter and names the ones that change the run.
Copied from the Raft model (examples/raft/tests); works on any model with a `seed` setting. It never edits the model.
"""
import csv
import pathlib
import sys
import tempfile
from xml.etree import ElementTree
from xml.sax.saxutils import escape

here = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(here / "tools"))
import nlrun  # noqa: E402

csv.field_size_limit(1 << 30)

PROBE = "(list random-float 1 random-float 1 random 1000000)"


def watchers(model):
    """NetLogo commands that read every monitor and run every plot pen's update code once."""
    root = ElementTree.parse(model).getroot()
    out = []
    for i, m in enumerate(root.iter("monitor")):
        if (m.text or "").strip():
            out.append(f"let watch-{i} ({m.text.strip()})")
    for p in root.iter("plot"):
        for pen in p.iter("pen"):
            code = (pen.findtext("update") or "").strip()
            if code:
                out.append(f'set-current-plot "{p.get("display")}" set-current-plot-pen "{pen.get("display")}" {code}')
    return out


def value(v):
    if v in ("true", "false"):
        return v
    try:
        float(v)
        return v
    except ValueError:
        return f"&quot;{v}&quot;"


def main():
    args = [a for a in sys.argv[1:]]
    state = None
    each = "--each" in args
    if each:
        args.remove("--each")
    if "--state" in args:
        i = args.index("--state")
        state = args[i + 1]
        del args[i:i + 2]
    model, ticks, seed = str(pathlib.Path(args[0]).resolve()), int(args[1]), args[2]
    settings = dict(a.split("=", 1) for a in args[3:])
    settings["seed"] = seed
    watch = watchers(model)
    cs = "".join(f'<enumeratedValueSet variable="{k}"><value value="{value(v)}"/></enumeratedValueSet>'
                 for k, v in settings.items())
    metrics = f"<metric>{escape(PROBE)}</metric>" + (f"<metric>{escape(state)}</metric>" if state else "")
    xml = '<?xml version="1.0" encoding="utf-8"?><experiments>'
    runs = [("plain", "go"), ("watched", "go\n" + "\n".join(watch))]
    if each:
        runs += [(f"one-{i}", "go\n" + w) for i, w in enumerate(watch)]
    for name, go in runs:
        xml += (f'<experiment name="{name}" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" '
                f'timeLimit="{ticks}"><setup>setup</setup><go>{escape(go)}</go><metrics>{metrics}</metrics>'
                f"<constants>{cs}</constants></experiment>")
    xml += "</experiments>"
    with tempfile.TemporaryDirectory() as tmp:
        t = pathlib.Path(tmp)
        (t / "setup.xml").write_text(xml, encoding="utf-8")
        results = {}
        for name, _ in runs:
            r = nlrun.run(model, name, str(t / f"{name}.csv"), str(t / "setup.xml"))
            if r.returncode != 0:
                sys.exit(f"{name}: NetLogo failed\n{r.stdout[-2000:]}\n{r.stderr[-2000:]}")
            rows = list(csv.reader(open(t / f"{name}.csv", encoding="utf-8", newline="")))
            h = next(i for i, x in enumerate(rows) if x and x[0] == "[run number]")
            results[name] = rows[h + 1][rows[h].index(PROBE):]
    same = results["plain"] == results["watched"]
    print(f"{pathlib.Path(model).name}, seed {seed}, {ticks} ticks, {len(watch)} reporters watched each tick: "
          f"{'IDENTICAL' if same else 'DIFFERENT'}")
    print("  plain:  ", results["plain"][0])
    print("  watched:", results["watched"][0])
    if each:
        for i, w in enumerate(watch):
            if results[f"one-{i}"] != results["plain"]:
                print("  draws from the generator:", w)
    sys.exit(0 if same else 1)


if __name__ == "__main__":
    main()
