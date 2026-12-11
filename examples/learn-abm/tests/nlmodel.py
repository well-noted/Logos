"""Helpers the Learn ABM tests share: the .nlogox format and a headless NetLogo 7.0.4 runner.

    from nlmodel import run_many, with_code      # the checks (test_models.py)

Nothing here touches the engine.
"""
import csv
import io
import os
import pathlib
import re
import subprocess
import tempfile
from xml.sax.saxutils import escape

from shapes import LINK_SHAPES, SHAPES

WINDOWS = os.name == "nt"
BASE = os.environ.get("NETLOGO_HOME", r"C:\Program Files\NetLogo 7.0.4" if WINDOWS else os.path.expanduser("~/opt/netlogo-7.0.4-windows-layout"))
JAVA_HOME = os.environ.get("JAVA_HOME", r"C:\Program Files\Eclipse Adoptium\jdk-17.0.20.101-hotspot" if WINDOWS else os.path.expanduser("~/opt/jdk17"))


def argb(r, g, b):
    return ((0xFF << 24) | (r << 16) | (g << 8) | b) - (1 << 32)


def button(x, y, name, forever=False, w=100, h=40, command=None):
    cmd = command or name
    return (f'    <button x="{x}" y="{y}" height="{h}" disableUntilTicks="{"true" if forever else "false"}" forever="{"true" if forever else "false"}" '
            f'kind="Observer" width="{w}" display="{escape(name)}">{escape(cmd)}</button>\n')


def slider(x, y, name, lo, hi, default, step=1, units="", w=215):
    u = f' units="{units}"' if units else ""
    return (f'    <slider x="{x}" step="{step}" y="{y}" max="{hi}" width="{w}" display="{name}" height="50" '
            f'min="{lo}" direction="Horizontal" default="{default}" variable="{name}"{u}></slider>\n')


def switch(x, y, name, on=False, w=215):
    return f'    <switch x="{x}" y="{y}" height="40" on="{"true" if on else "false"}" variable="{name}" width="{w}" display="{name}"></switch>\n'


def chooser(x, y, name, choices, current=0, w=215):
    cs = "".join(f'      <choice type="string" value="{c}"></choice>\n' for c in choices)
    return f'    <chooser x="{x}" y="{y}" height="60" variable="{name}" current="{current}" width="{w}" display="{name}">\n{cs}    </chooser>\n'


def note(x, y, text, w=215, h=40):
    return (f'    <note x="{x}" y="{y}" backgroundDark="0" fontSize="11" width="{w}" markdown="false" height="{h}" '
            f'textColorDark="-1" textColorLight="-16777216" backgroundLight="0">{escape(text)}</note>\n')


def monitor(x, y, name, reporter, w=100, precision=0):
    return f'    <monitor x="{x}" precision="{precision}" y="{y}" height="45" fontSize="11" width="{w}" display="{escape(name)}">{escape(reporter)}</monitor>\n'


def view(x, y, half, size, wrap=True):
    t = "true" if wrap else "false"
    return (f'    <view x="{x}" wrappingAllowedX="{t}" y="{y}" frameRate="30.0" minPycor="-{half}" height="{(2*half+1)*size}" showTickCounter="true" '
            f'patchSize="{size}.0" fontSize="10" wrappingAllowedY="{t}" width="{(2*half+1)*size}" tickCounterLabel="ticks" maxPycor="{half}" '
            f'updateMode="1" maxPxcor="{half}" minPxcor="-{half}"></view>\n')


def plot(x, y, w, h, title, xaxis, yaxis, pens, ymax=100.0, ymin=0.0, xmax=100.0):
    """pens: (name, color, update command)."""
    ps = ""
    for n, c, upd in pens:
        ps += (f'      <pen interval="1.0" mode="0" display="{escape(n)}" color="{c}" legend="true">\n'
               f'        <setup></setup>\n        <update>{escape(upd)}</update>\n      </pen>\n')
    return (f'    <plot x="{x}" autoPlotX="true" yMax="{ymax}" autoPlotY="true" yAxis="{yaxis}" y="{y}" xMin="0.0" height="{h}" '
            f'legend="true" xMax="{xmax}" yMin="{ymin}" width="{w}" xAxis="{xaxis}" display="{escape(title)}">\n'
            f'      <setup></setup>\n      <update></update>\n{ps}    </plot>\n')


class Model:
    def __init__(self, code, widgets, info, shapes=("default",), experiments="", links=False):
        self.code, self.widgets, self.info, self.shapes, self.experiments, self.links = code, widgets, info, shapes, experiments, links

    def xml(self):
        out = '<?xml version="1.0" encoding="utf-8"?>\n<model version="NetLogo 7.0.4" snapToGrid="true">\n'
        out += f"  <code><![CDATA[{self.code}]]></code>\n  <widgets>\n{self.widgets}  </widgets>\n"
        out += f"  <info><![CDATA[{self.info}]]></info>\n  <turtleShapes>\n" + "".join(SHAPES[s] for s in self.shapes) + "  </turtleShapes>\n"
        out += LINK_SHAPES
        if self.experiments:
            out += self.experiments
        return out + "</model>\n"

    def write(self, path):
        with open(path, "w", encoding="utf-8", newline="") as f:
            f.write(self.xml())


def jar():
    for folder in (("app",), ("lib", "app")):
        p = os.path.join(BASE, *folder, "netlogo-7.0.4.jar")
        if os.path.isfile(p):
            return p
    raise FileNotFoundError("NetLogo's jar")


def run_many(model_xml, setup, go, metrics, reps, stop=None, ticks=None, constants=None, vary=None, timeout=1800, every_step=False, check_steps=False):
    """Runs a BehaviorSpace experiment headless in NetLogo 7.0.4 and returns the table rows as dicts.

    reps: the seeds, 1 to reps. A run's seed is set by `random-seed run-seed` before `setup`, with the
    global `run-seed` swept over 1..reps (added here; the model's own code is not changed).
    constants: {slider: value}; vary: {slider: [values]}.

    NetLogo 7.0.4 headless hides a runtime error in a BehaviorSpace run (exit code 0, no message, and
    the table still gets a row), so setup and go are wrapped to print an error line, and a RuntimeError
    is raised when the output has one or the exit code is not 0. With check_steps, for a model whose
    go ticks once per step and never stops itself, a ticks metric is added and the table is refused
    when ticks is behind the step or (every_step) a run has fewer than ticks + 1 rows.
    """
    xml = model_xml
    if re.search(r"^globals\s*\[", xml, re.M):
        xml = re.sub(r"^globals\s*\[", "globals [ run-seed ", xml, count=1, flags=re.M)
    else:
        xml = re.sub(r"<code><!\[CDATA\[", "<code><![CDATA[globals [ run-seed ]\n", xml, count=1)
    seeds = "".join(f'<value value="{i}"></value>' for i in range(1, reps + 1))
    vs = f'<enumeratedValueSet variable="run-seed">{seeds}</enumeratedValueSet>'
    for k, v in (vary or {}).items():
        vs += f'<enumeratedValueSet variable="{k}">' + "".join(f'<value value="{escape(str(x), {chr(34): "&quot;"})}"></value>' for x in v) + "</enumeratedValueSet>"
    for k, v in (constants or {}).items():
        vs += f'<enumeratedValueSet variable="{k}"><value value="{escape(str(v), {chr(34): "&quot;"})}"></value></enumeratedValueSet>'
    exp = (f'<experiments><experiment name="check" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="{"true" if every_step else "false"}"'
           f'{f" timeLimit={chr(34)}{ticks}{chr(34)}" if ticks else ""}>'
           f"<setup>random-seed run-seed {escape(wrap(setup, 'setup'))}</setup><go>{escape(wrap(go, 'go'))}</go>"
           + (f"<exitCondition>{escape(stop)}</exitCondition>" if stop else "")
           + "<metrics>" + "".join(f"<metric>{escape(m)}</metric>" for m in (metrics if "ticks" in metrics or not check_steps else [*metrics, "ticks"])) + f"</metrics><subExperiments><subExperiment>{vs}</subExperiment></subExperiments></experiment></experiments>")
    xml = re.sub(r"</model>\s*$", exp + "</model>", xml.rstrip())
    with tempfile.TemporaryDirectory() as d:
        mp, tp = os.path.join(d, "m.nlogox"), os.path.join(d, "t.csv")
        pathlib.Path(mp).write_text(xml, encoding="utf-8")
        cmd = [
            os.path.join(JAVA_HOME, "bin", "java.exe" if WINDOWS else "java"), "-XX:MaxRAMPercentage=50", "-Dfile.encoding=UTF-8",
            f"-Dnetlogo.docs.dir={BASE}", f"-Dnetlogo.models.dir={os.path.join(BASE, 'models')}", f"-Dnetlogo.extensions.dir={os.path.join(BASE, 'extensions')}",
            "--add-exports=java.base/java.lang=ALL-UNNAMED", "--add-exports=java.desktop/sun.awt=ALL-UNNAMED", "--add-exports=java.desktop/sun.java2d=ALL-UNNAMED",
            "-classpath", jar(), "org.nlogo.headless.Main", "--model", mp, "--experiment", "check", "--table", tp, "--threads", "4",
        ]
        r = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
        output = r.stdout + "\n" + r.stderr
        errors = [line.strip() for line in output.splitlines() if ERROR_MARK in line]
        if errors:
            raise RuntimeError(errors[0])
        if r.returncode != 0:
            raise RuntimeError(f"NetLogo exited with {r.returncode}:\n" + output[-3000:])
        if not os.path.isfile(tp):
            raise RuntimeError("NetLogo did not write a table:\n" + (r.stdout + r.stderr)[-3000:])
        rows = list(csv.reader(io.StringIO(pathlib.Path(tp).read_text(encoding="utf-8"))))
    head = next((i for i, row in enumerate(rows) if row and row[0] == "[run number]"), None)
    if head is None:
        raise RuntimeError("no table: " + (r.stdout + r.stderr)[-3000:])
    names = rows[head]
    table = [dict(zip(names, row)) for row in rows[head + 1:]]
    why = _table_failure(table, ticks if every_step else None, stop is not None) if check_steps else None
    if why:
        raise RuntimeError(why)
    return table


ERROR_MARK = "NETLOGO ERROR"


def wrap(commands, where):
    """Commands wrapped so that an error in them is printed before it is raised again."""
    return f'carefully [ {commands} ] [ print (word "{ERROR_MARK} in {where}: " error-message) error error-message ]'


def _table_failure(table, steps, early_stop):
    """Why a table is not a finished run (ticks behind the step, a run with too few rows), or None."""
    runs = {}
    for row in table:
        if float(row["ticks"]) != float(row["[step]"]):
            return f"run {row['[run number]']}: ticks is {row['ticks']} at step {row['[step]']}: a step stopped partway"
        runs.setdefault(row["[run number]"], []).append(row)
    if steps:
        for run, mine in runs.items():
            if len(mine) != steps + 1 and not (early_stop and len(mine) < steps + 1):
                return f"run {run} has {len(mine)} rows for {steps} steps"
    return None


def compiles(model_xml, timeout=300):
    """True, or the error text, from opening the model headless in NetLogo 7.0.4 (setup runs once)."""
    try:
        run_many(model_xml, "setup", "tick", ["ticks"], 1, ticks=1)
        return True
    except RuntimeError as e:
        return str(e)


def with_code(model_xml, extra):
    """The model with extra procedures appended to its code (for the checks; never shipped)."""
    return model_xml.replace("]]></code>", "\n" + extra + "\n]]></code>", 1)
