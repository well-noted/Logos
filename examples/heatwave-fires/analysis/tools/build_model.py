"""Build heatwave-fires.nlogox from src/: code.nls (with the move tables of the fire-spread reference
script appended), info-body.md, and the widgets and experiments below.

    python tools/build_model.py                    the model
    python tools/build_model.py --no-suppression OUT.nlogox
                                                   the same model with the suppression code removed (claim H12)
"""
import math
import os
import pathlib
import re
import sys
from xml.sax.saxutils import escape, quoteattr

here = pathlib.Path(__file__).resolve().parents[1]
src = here / "src"
sys.path.insert(0, str(here.parents[1] / "research" / "heatwave-fires" / "fixtures"))
import fire_spread_ref as ref  # noqa: E402


def read(name):
    return (src / name).read_text(encoding="utf-8").replace("\r\n", "\n")


def move_tables():
    """moves-8, moves-16 and moves-32: [dx dy-north length ux uy den parts], parts [[dcol drow-south weight] ...],
    in the reference script's order and numbers (spec, section 5.2)."""
    out = []
    for n in (8, 16, 32):
        items = []
        for dx, dy in ref.moves(n):
            parts, den = ref.crossing(dx, dy)
            k = float(dx * dx + dy * dy)
            norm = math.sqrt(k)
            ux, uy = dx / norm, (0 - dy) / norm
            ps = " ".join(f"[{pc} {pr} {w}]" for (pc, pr), w in parts)
            items.append(f"(list {dx} {0 - dy} (cell-size * {repr(norm)}) {repr(ux)} {repr(uy)} {float(den)!r} [{ps}])")
        out.append(f"to-report moves-{n}\n  report (list\n    " + "\n    ".join(items) + "\n  )\nend\n")
    return "\n;; ---------------------------------------------------------------- move tables (generated)\n\n" + "\n".join(out)


def model_code(suppression=True):
    c = read("code.nls")
    if not suppression:
        c = re.sub(r"[ \t]*;; @suppression begin\n.*?;; @suppression end\n", "", c, flags=re.S)
    return c + move_tables()


def button(x, y, w, display, code, forever=False, h=36):
    return (f'    <button x="{x}" y="{y}" height="{h}" disableUntilTicks="false" forever="{str(forever).lower()}" '
            f'kind="Observer" width="{w}" display={quoteattr(display)}>{escape(code)}</button>')


def slider(x, y, var, lo, hi, default, step, w=230, units=None):
    u = f" units={quoteattr(units)}" if units else ""
    return (f'    <slider x="{x}" step="{step}" y="{y}" max="{hi}" width="{w}" display={quoteattr(var)} height="50" '
            f'min="{lo}" direction="Horizontal" default="{float(default)}" variable={quoteattr(var)}{u}></slider>')


def chooser(x, y, var, choices, current=0, w=230):
    cs = "\n".join(
        f'      <choice type="{"double" if isinstance(c, (int, float)) else "string"}" value={quoteattr(str(c))}></choice>'
        for c in choices)
    return (f'    <chooser x="{x}" y="{y}" height="45" variable={quoteattr(var)} current="{current}" width="{w}" '
            f"display={quoteattr(var)}>\n{cs}\n    </chooser>")


def switch(x, y, var, on, w=230):
    return (f'    <switch x="{x}" y="{y}" height="40" on="{str(on).lower()}" variable={quoteattr(var)} width="{w}" '
            f"display={quoteattr(var)}></switch>")


def inputbox(x, y, var, value):
    return (f'    <input x="{x}" y="{y}" height="60" variable={quoteattr(var)} multiline="false" width="230" type="string">'
            f"{escape(value)}</input>")


def monitor(x, y, w, display, code, precision=0, h=50):
    return (f'    <monitor x="{x}" precision="{precision}" y="{y}" height="{h}" fontSize="11" width="{w}" '
            f"display={quoteattr(display)}>{escape(code)}</monitor>")


def note(x, y, w, h, text, size=11):
    return (f'    <note x="{x}" y="{y}" backgroundDark="0" fontSize="{size}" width="{w}" markdown="false" height="{h}" '
            f'textColorDark="-1" textColorLight="-16777216" backgroundLight="0">{escape(text)}</note>')


def plot(x, y, w, h, name, xlabel, ylabel, pens, ymax=10):
    pen_xml = "\n".join(
        f'      <pen interval="1.0" mode="0" display={quoteattr(label)} color="{color}" legend="true">'
        f"<setup></setup><update>{escape(code)}</update></pen>" for label, color, code in pens)
    return (f'    <plot x="{x}" autoPlotX="true" yMax="{float(ymax)}" autoPlotY="true" yAxis={quoteattr(ylabel)} y="{y}" '
            f'xMin="0.0" height="{h}" legend="true" xMax="360.0" yMin="0.0" width="{w}" xAxis={quoteattr(xlabel)} '
            f"display={quoteattr(name)}>\n      <setup></setup>\n      <update></update>\n{pen_xml}\n    </plot>")


def argb(r, g, b):
    return ((255 << 24) | (r << 16) | (g << 8) | b) - (1 << 32)


START = (
    "START HERE. Two summers, 80 years apart: the heatwaves of July 1941 and June 2021 in British Columbia. "
    "The picture is real ground, 100 m to a patch: the North Shore mountains above Vancouver, or the canyon around "
    "Lytton. Fire spreads by the hour under each summer's real weather.\n"
    "Press setup, then go. Then follow TRY THIS under the picture.\n"
    "A teaching and research model, not a fire forecast."
)
LEGEND = (
    "THE PICTURE. Greens: forest fuels (dark: conifer; middle: mixedwood; light: aspen); pale lime: grass; blue: "
    "water; light gray: ground that doesn't burn. Fire: orange = burning this hour, red = burning in the last six "
    "hours, charcoal brown = burned. White x = an ignition. background changes what is under the fire: fuels, elevation, or the "
    "mapped 1941 fires (orange) and the 2021 Lytton Creek perimeter (yellow)."
)
COLOR_KEY = (
    "COLOR KEY (in tools that color settings): lime = the place; cyan = the weather; blue = ignitions and "
    "firefighting; gray = the run; red = take it apart (off is the real model)."
)
TRY = (
    "TRY THIS\n\n"
    "1. The near miss. place North Shore, weather 2021, ignitions 1941 lightning, setup, go. The lightning of July "
    "17, 1941, under the weather that followed the 2021 heat.\n\n"
    "2. The same fires under their own weather: weather 1941. Compare burned area.\n\n"
    "3. Swap only the days after the heat: weather 1941 then 2021, and 2021 then 1941.\n\n"
    "4. Lytton. place Lytton, ignitions 2021 Lytton start, weather 2021. Then background 1941 fires and the 2021 "
    "perimeter to compare with what burned.\n\n"
    "5. Take it apart: no-wind?, no-slope?, no-drought-memory?. Which matters most?\n\n"
    "6. Light your own fire: press light a fire by clicking, click a ridge, then a valley.\n\n"
    "WHERE TO LOOK. The FWI plot draws both summers, aligned on the hottest day (day 0). The gap after day 0 is "
    "the story."
)

LEFT, VIEW_X = 10, 250
VIEW_W, VIEW_H = 438, 269  # patches of the North Shore window; set-patch-size fits the view at setup
PATCH = 1.6
RIGHT = VIEW_X + int(VIEW_W * PATCH) + 14

GROUP_COLORS = {"place": "lime", "weather": "cyan", "ignitions": "blue", "fire": "blue", "run": "gray", "apart": "red"}
GROUPS = {
    "place": ["place", "background", "fuel-source", "internal-data-folder", "code-13-burns?", "grass-curing"],
    "weather": ["weather", "weather-source", "day-0"],
    "ignitions": ["ignitions", "lightning-count", "hold-ffmc"],
    "fire": ["suppression?", "attack-hours", "catch-ha"],
    "run": ["seed", "fixed-seed?", "neighborhood"],
    "apart": ["no-slope?", "no-wind?", "no-drought-memory?"],
}


def color_lines():
    return "".join(f"; @widget-color {v} {GROUP_COLORS[g]}\n" for g, vs in GROUPS.items() for v in vs)


PLACES = ["North Shore (1941 fires)", "Lytton (2021 fire)"]
WEATHERS = ["2021", "1941", "1941 then 2021", "2021 then 1941"]
IGNITIONS = ["1941 lightning", "2021 Lytton start", "both", "none (click your own)"]
SOURCES = ["ERA5", "station records"]
DAY0S = ["the design's (Lytton's peak)", "each window's own peak"]
# The committed default is the relative name. tools/run_claims.py --2014b builds a throwaway copy of the model with
# HEATWAVE_INTERNAL_DATA set to the folder that holds the internal grids, so no local path is ever committed.
INTERNAL = os.environ.get("HEATWAVE_INTERNAL_DATA", "internal-data")
FUELS = ["2026 grid", "2014b pre-fire grid (internal)"]
SHOWS = ["fuels", "elevation", "1941 fires and the 2021 perimeter"]


def left_column():
    out, y = [], 10
    out.append(note(LEFT, y, 230, 205, START, 12)); y += 210
    out += [button(LEFT, y, 73, "setup", "setup"), button(LEFT + 78, y, 73, "go", "go", forever=True),
            button(LEFT + 156, y, 74, "go 1 hour", "go")]; y += 40
    out.append(button(LEFT, y, 230, "go 1 day", "repeat 24 [ go ]")); y += 42

    def head(text):
        nonlocal y
        lines = text.count("\n") + 1
        out.append(note(LEFT, y, 230, 18 * lines + 6, text)); y += 18 * lines + 8

    def add(w, h):
        nonlocal y
        out.append(w(y)); y += h

    head("1. THE PLACE (press setup after\nchanging the place)")
    add(lambda y: chooser(LEFT, y, "place", PLACES, 0), 50)
    add(lambda y: chooser(LEFT, y, "background", SHOWS, 0), 50)
    add(lambda y: chooser(LEFT, y, "fuel-source", FUELS, 0), 55)
    add(lambda y: inputbox(LEFT, y, "internal-data-folder", INTERNAL), 64)
    add(lambda y: switch(LEFT, y, "code-13-burns?", True), 45)
    add(lambda y: slider(LEFT, y, "grass-curing", 0, 100, 80, 5, units="% (assumed)"), 58)
    head("2. THE WEATHER (ERA5, hour by hour;\nday 0 is each summer's hottest day)")
    add(lambda y: chooser(LEFT, y, "weather", WEATHERS, 0), 55)
    add(lambda y: chooser(LEFT, y, "weather-source", SOURCES, 0), 55)
    add(lambda y: chooser(LEFT, y, "day-0", DAY0S, 0), 55)
    head("3. IGNITIONS")
    add(lambda y: chooser(LEFT, y, "ignitions", IGNITIONS, 0), 50)
    add(lambda y: slider(LEFT, y, "lightning-count", 0, 120, 22, 1, units="fires"), 55)
    add(lambda y: slider(LEFT, y, "hold-ffmc", 0, 100, 80, 1, units="FFMC"), 55)
    add(lambda y: button(LEFT, y, 230, "light a fire by clicking", "light-by-click", forever=True), 44)
    head("4. FIREFIGHTING (off for the comparison;\nits settings are assumptions)")
    add(lambda y: switch(LEFT, y, "suppression?", False), 45)
    add(lambda y: slider(LEFT, y, "attack-hours", 1, 24, 4, 1, units="hours"), 55)
    add(lambda y: slider(LEFT, y, "catch-ha", 0, 100, 4, 1, units="ha"), 60)
    head("5. THE RUN")
    add(lambda y: slider(LEFT, y, "seed", 1, 1000, 1, 1), 55)
    add(lambda y: switch(LEFT, y, "fixed-seed?", False), 42)
    add(lambda y: chooser(LEFT, y, "neighborhood", [16, 8, 32], 0), 55)
    head("6. TAKE IT APART (off is the real model)")
    add(lambda y: switch(LEFT, y, "no-slope?", False), 42)
    add(lambda y: switch(LEFT, y, "no-wind?", False), 42)
    add(lambda y: switch(LEFT, y, "no-drought-memory?", False), 45)
    return out


VIEW_PX_H = int(VIEW_H * PATCH)
widgets = left_column() + [
    f'    <view x="{VIEW_X}" wrappingAllowedX="false" y="10" frameRate="30.0" minPycor="0" height="{VIEW_PX_H}" '
    f'showTickCounter="true" patchSize="{PATCH}" fontSize="10" wrappingAllowedY="false" width="{int(VIEW_W * PATCH)}" '
    f'maxPycor="{VIEW_H - 1}" updateMode="1" maxPxcor="{VIEW_W - 1}" minPxcor="0" tickCounterLabel="hours"></view>',
    note(VIEW_X, VIEW_PX_H + 20, int(VIEW_W * PATCH), 85, LEGEND),
    note(VIEW_X, VIEW_PX_H + 110, int(VIEW_W * PATCH), 40, COLOR_KEY),
    note(VIEW_X, VIEW_PX_H + 155, int(VIEW_W * PATCH), 330, TRY),
    monitor(RIGHT, 10, 300, "time", "now-text"),
    monitor(RIGHT, 65, 95, "temp (C)", "now-temp", 1),
    monitor(RIGHT + 102, 65, 95, "RH (%)", "now-rh", 0),
    monitor(RIGHT + 204, 65, 96, "wind (km/h)", "now-wind", 0),
    monitor(RIGHT, 120, 95, "rain (mm)", "now-rain", 1),
    monitor(RIGHT + 102, 120, 95, "FFMC", "now-ffmc", 1),
    monitor(RIGHT + 204, 120, 96, "ISI", "now-isi", 1),
    monitor(RIGHT, 175, 95, "DMC", "now-dmc", 0),
    monitor(RIGHT + 102, 175, 95, "DC", "now-dc", 0),
    monitor(RIGHT + 204, 175, 96, "BUI", "now-bui", 0),
    monitor(RIGHT, 230, 95, "FWI", "now-fwi", 1),
    monitor(RIGHT + 102, 230, 95, "burned (ha)", "burned-ha", 0),
    monitor(RIGHT + 204, 230, 96, "active fires", "active-fires", 0),
    monitor(RIGHT, 285, 145, "largest fire (ha)", "largest-fire-ha", 0),
    monitor(RIGHT + 155, 285, 145, "fires that held", "held-count", 0),
    monitor(RIGHT, 340, 145, "fires caught", "caught-count", 0),
    plot(RIGHT, 400, 300, 190, "fire weather index, both summers", "hours from day -2", "FWI", [
        ("1941", argb(46, 134, 193), "plot item (min list ticks (run-hours - 1)) fwi-1941"),
        ("2021", argb(192, 57, 43), "plot item (min list ticks (run-hours - 1)) fwi-2021")], 40),
    plot(RIGHT, 595, 300, 170, "temperature and humidity", "hours from day -2", "C, %", [
        ("temp (C)", argb(192, 57, 43), "plot now-temp"), ("RH (%)", argb(46, 134, 193), "plot now-rh")], 60),
    plot(RIGHT, 770, 300, 170, "burned area", "hours from day -2", "ha", [
        ("burned", argb(59, 47, 42), "plot burned-ha")], 100),
]

SHAPES = '''    <shape name="default" rotatable="true" editableColorIndex="0">
      <polygon color="-1920102913" filled="true" marked="true"><point x="150" y="5"></point><point x="40" y="250"></point><point x="150" y="205"></point><point x="260" y="250"></point></polygon>
    </shape>
    <shape name="x" rotatable="false" editableColorIndex="0">
      <polygon color="-1920102913" filled="true" marked="true"><point x="270" y="75"></point><point x="225" y="30"></point><point x="30" y="225"></point><point x="75" y="270"></point></polygon>
      <polygon color="-1920102913" filled="true" marked="true"><point x="30" y="75"></point><point x="75" y="30"></point><point x="270" y="225"></point><point x="225" y="270"></point></polygon>
    </shape>
'''

DEFAULTS = {
    "place": PLACES[0], "background": "fuels", "fuel-source": FUELS[0], "internal-data-folder": INTERNAL, "code-13-burns?": True, "grass-curing": 80, "weather": "2021",
    "weather-source": SOURCES[0], "day-0": DAY0S[0],
    "ignitions": "1941 lightning", "lightning-count": 22, "hold-ffmc": 80, "suppression?": False, "attack-hours": 4,
    "catch-ha": 4, "neighborhood": 16, "fixed-seed?": True, "no-slope?": False, "no-wind?": False, "no-drought-memory?": False,
}
METRICS = [
    "rng-probe", "burned-ha", "held-count", "caught-count", "largest-fire-ha", "median-fire-ha", "stopped-share",
    "fire-sizes", "grid-digest", "bui-branch-hours", "lytton-metrics", "max fwi-1941", "max fwi-2021", "fuel-source-used",
]


def value(v):
    if isinstance(v, bool):
        return str(v).lower()
    if isinstance(v, str):
        return f"&quot;{v}&quot;"
    return str(v)


def experiment(name, seeds, **over):
    settings = dict(DEFAULTS)
    for k, v in over.items():
        settings[k.replace("Q", "?").replace("_", "-")] = v
    ms = "\n".join(f"        <metric>{escape(m)}</metric>" for m in METRICS)
    cs = "\n".join(f'        <enumeratedValueSet variable="{k}"><value value="{value(v)}"></value></enumeratedValueSet>'
                   for k, v in settings.items())
    return (f'    <experiment name="{name}" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="360">\n'
            "      <setup>setup</setup>\n      <go>go</go>\n"
            f"      <metrics>\n{ms}\n      </metrics>\n      <constants>\n{cs}\n"
            '        <enumeratedValueSet variable="seed">'
            + "".join(f'<value value="{k}"></value>' for k in range(seeds[0], seeds[1] + 1)) + "</enumeratedValueSet>\n"
            "      </constants>\n    </experiment>")


NS = dict(place=PLACES[0], ignitions="1941 lightning", lightning_count=22)
LY = dict(place=PLACES[1], ignitions="2021 Lytton start", weather="2021")
SETS = {
    "h5b-lytton": ((1, 1), LY),
    "h6-1941": ((1, 20), dict(NS, weather="1941")),
    "h7-2021": ((1, 20), dict(NS, weather="2021")),
    "h8-1941-then-2021": ((1, 20), dict(NS, weather="1941 then 2021")),
    "h8-2021-then-1941": ((1, 20), dict(NS, weather="2021 then 1941")),
    "h11-supp-1941": ((1, 20), dict(NS, weather="1941", suppressionQ=True)),
    "h11-supp-2021": ((1, 20), dict(NS, weather="2021", suppressionQ=True)),
    "sens13-h6": ((1, 20), dict(NS, weather="1941", code_13_burnsQ=False)),
    "sens13-h7": ((1, 20), dict(NS, weather="2021", code_13_burnsQ=False)),
    "sens13-h5b": ((1, 1), dict(LY, code_13_burnsQ=False)),
    "h7b-1941": ((1, 20), dict(NS, weather="1941", day_0=DAY0S[1])),
    "h7b-2021": ((1, 20), dict(NS, weather="2021", day_0=DAY0S[1])),
    "h7c-1941": ((1, 20), dict(NS, weather="1941", weather_source=SOURCES[1])),
    "h7c-2021": ((1, 20), dict(NS, weather="2021", weather_source=SOURCES[1])),
}
DET = ["h5b-lytton", "h7-2021", "h8-1941-then-2021"]
# The rerun with the 2014b pre-fire grid (claims whose results depend on fuels), beside the originals. H5 itself is
# runnable on this grid (pre-fire fuels); H5b is its twin on the same grid. The code-13 sensitivity has no meaning
# here (the 2014b grid has no code 13).
R14 = {"r14-" + n: (s, dict(o, fuel_source=FUELS[1])) for n, (s, o) in SETS.items() if not n.startswith("sens13")}
experiments = [experiment(n, s, **o) for n, (s, o) in SETS.items()]
experiments += [experiment(n, s, **o) for n, (s, o) in R14.items()]
experiments += [experiment("determinism-r14-h5b-lytton", (1, 1), **R14["r14-h5b-lytton"][1])]
experiments += [experiment(f"determinism-{n}", (1, 3) if SETS[n][0][1] > 1 else (1, 1), **SETS[n][1]) for n in DET]


def build(out, suppression=True):
    doc = ('<?xml version="1.0" encoding="utf-8"?>\n<model version="NetLogo 7.0.4" snapToGrid="false">\n'
           "  <code><![CDATA[" + model_code(suppression) + color_lines() + "]]></code>\n  <widgets>\n" +
           "\n".join(widgets) + "\n  </widgets>\n"
           "  <info><![CDATA[" + read("info-body.md") + "]]></info>\n  <turtleShapes>\n" + SHAPES +
           "  </turtleShapes>\n  <linkShapes>\n  </linkShapes>\n  <previewCommands>setup repeat 120 [ go ]</previewCommands>\n"
           "  <experiments>\n" + "\n".join(experiments) + "\n  </experiments>\n</model>\n")
    pathlib.Path(out).write_text(doc, encoding="utf-8", newline="\n")
    print("wrote", out, len(doc))


if __name__ == "__main__":
    if "--out" in sys.argv:
        build(sys.argv[sys.argv.index("--out") + 1])
    elif "--no-suppression" in sys.argv:
        build(sys.argv[sys.argv.index("--no-suppression") + 1], suppression=False)
    else:
        build(here / "heatwave-fires.nlogox")
