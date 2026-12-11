"""Build corded-ware.nlogox from src/ (code.nls and info-body.md) and the widgets, shapes and experiments below.
Run from anywhere: python tools/build_model.py
"""
import pathlib
from xml.sax.saxutils import escape, quoteattr

here = pathlib.Path(__file__).resolve().parents[1]
src = here / "src"


def read(name):
    return (src / name).read_text(encoding="utf-8").replace("\r\n", "\n")


def button(x, y, w, display, code, forever=False, h=40):
    return (
        f'    <button x="{x}" y="{y}" height="{h}" disableUntilTicks="false" '
        f'forever="{str(forever).lower()}" kind="Observer" width="{w}" display={quoteattr(display)}>'
        f"{escape(code)}</button>"
    )


def slider(x, y, var, lo, hi, default, step, w=250, units=None):
    u = f" units={quoteattr(units)}" if units else ""
    return (
        f'    <slider x="{x}" step="{step}" y="{y}" max="{hi}" width="{w}" display={quoteattr(var)} height="50" '
        f'min="{lo}" direction="Horizontal" default="{float(default)}" variable={quoteattr(var)}{u}></slider>'
    )


def chooser(x, y, var, choices, current=0, w=250):
    cs = "\n".join(f'      <choice type="string" value={quoteattr(c)}></choice>' for c in choices)
    return (
        f'    <chooser x="{x}" y="{y}" height="45" variable={quoteattr(var)} current="{current}" width="{w}" '
        f"display={quoteattr(var)}>\n{cs}\n    </chooser>"
    )


def switch(x, y, var, on, w=250):
    return (
        f'    <switch x="{x}" y="{y}" height="40" on="{str(on).lower()}" variable={quoteattr(var)} width="{w}" '
        f"display={quoteattr(var)}></switch>"
    )


def monitor(x, y, w, display, code, precision=0, h=55):
    return (
        f'    <monitor x="{x}" precision="{precision}" y="{y}" height="{h}" fontSize="11" width="{w}" '
        f"display={quoteattr(display)}>{escape(code)}</monitor>"
    )


def note(x, y, w, h, text, size=11, markdown=False):
    return (
        f'    <note x="{x}" y="{y}" backgroundDark="0" fontSize="{size}" width="{w}" markdown="{str(markdown).lower()}" height="{h}" '
        f'textColorDark="-1" textColorLight="-16777216" backgroundLight="0">{escape(text)}</note>'
    )


def plot(x, y, w, h, name, xlabel, ylabel, pens, ymax=1, xmax=600, legend=True, xmin=0):
    pen_xml = "\n".join(
        f'      <pen interval="1.0" mode="{mode}" display={quoteattr(label)} color="{color}" legend="true">'
        f"<setup></setup><update>{escape(code)}</update></pen>"
        for label, color, code, mode in pens
    )
    return (
        f'    <plot x="{x}" autoPlotX="true" yMax="{float(ymax)}" autoPlotY="true" yAxis={quoteattr(ylabel)} y="{y}" '
        f'xMin="{float(xmin)}" height="{h}" legend="{str(legend).lower()}" xMax="{float(xmax)}" yMin="0.0" width="{w}" '
        f"xAxis={quoteattr(xlabel)} display={quoteattr(name)}>\n      <setup></setup>\n      <update></update>\n"
        f"{pen_xml}\n    </plot>"
    )


def argb(r, g, b):
    return ((255 << 24) | (r << 16) | (g << 8) | b) - (1 << 32)


ORANGE, YELLOW, MAGENTA, SKY, GRAY, BLACK = (argb(241, 106, 21), argb(237, 237, 49), argb(167, 27, 106),
                                             argb(45, 141, 190), argb(141, 141, 141), argb(0, 0, 0))
BROWN, GREEN, RED, BLUE = argb(157, 110, 72), argb(89, 176, 60), argb(215, 50, 41), argb(52, 93, 169)

MECHANISMS = ["takeover", "out-migration", "drift", "mixed"]

START = (
    "START HERE. Herders of the Corded Ware culture settle a river basin in Bohemia about 2900 BCE. Each house "
    "is a household; its color is its family line, passed from father to son (orange, yellow, and pink: early "
    "lines; blue: R1a-M417). Brown squares are cemeteries.\n"
    "Press setup, then go. One tick is one year; the run ends at 2300 BCE. Pick a narrowing-mechanism and watch "
    "whether one color takes over, and how the graves change."
)

COLOR_KEY = (
    "**COLOR KEY**\n\n"
    "The map:\n\n"
    "| Look | Meaning |\n"
    "|---|---|\n"
    "| orange, yellow or pink house | a household of an early family line (R1b-L151, Q1b or I2) |\n"
    "| blue house | a household of the R1a-M417 line |\n"
    "| tan square with a letter | a cemetery (A is the excavated one) |\n"
    "| dim gray square | an abandoned house site |\n"
    "| gray-green ground | pasture; the lighter, the richer |\n"
    "| thin cream line | an alliance between two households |\n"
    "| thick bright cyan line | an alliance made this year |\n\n"
    "The settings (in tools that color settings):\n\n"
    "| Color | Settings |\n"
    "|---|---|\n"
    "| blue | families, status and the mechanism |\n"
    "| cyan | land and climate |\n"
    "| gray | running and measuring |\n"
    "| red | broken on purpose (off is the real rule) |"
)

TRY = (
    "TRY THIS\n\n"
    "1. Run takeover, then out-migration, with the same seed. Both end with blue houses almost everywhere. Now "
    "compare the wealth plot: can you tell the two runs apart from the graves?\n\n"
    "2. Run drift. Blue rarely wins in three centuries. Make max-households small (15) and try again.\n\n"
    "3. Set inheritance-share to 0, then to 1, and compare the children's graves in the late phase.\n\n"
    "4. Turn on adorn-daughters?: girls carry ornaments their families invested in. Who has the richest child "
    "graves now?\n\n"
    "5. Turn on sample-like-paper?: the wealth plot then uses only as many graves as the paper had. How much "
    "does it jump from seed to seed?\n\n"
    "6. Press export graves at the end: the graves as a table any grave-wealth tool can score."
)

PLOT_KEY = (
    "**THE PLOTS**\n\n"
    "| Plot | What it shows |\n"
    "|---|---|\n"
    "| Lines over time | each family line's share of the men, by year (negative = BCE) |\n"
    "| Grave wealth by phase | the model's adult grave wealth and inequality, each divided by its early-phase value, beside the paper's (gray dots) |\n"
    "| Ages of the buried | the share of graves in each age class, beside the paper's Fig. 10 (gray dots) |\n\n"
    "Phases 1, 2 and 3 are early, middle and late."
)

LEFT, VIEW_X = 10, 275
PATCH, HALF_X, HALF_Y = 15, 20, 15
VIEW_W, VIEW_H = (2 * HALF_X + 1) * PATCH, (2 * HALF_Y + 1) * PATCH
RIGHT = VIEW_X + VIEW_W + 12

# The color scheme: one color per settings group.
GROUPS = {
    "gray": ["seed", "use-seed?", "index-level", "per-phase-weights?", "genomes-per-phase", "sample-like-paper?"],
    "blue": ["narrowing-mechanism", "takeover-strong?", "arrivals-a", "arrival-years", "emigration-rate", "arrival-rate-b",
             "mixed-weight", "ambition-advantage", "conflict-mortality", "displace-chance", "inheritance-share",
             "elder-respect", "status-effect", "feast-share", "bridewealth", "adorn-daughters?", "gac-bride-share", "fertility",
             "outside-bride-chance", "infant-burial", "child-burial", "founding-households"],
    "cyan": ["max-households", "climate-shock?", "pasture-productivity", "exchange-reach"],
    "red": ["weights-from-all-graves?"],
}


def color_lines():
    return "".join(f"; @widget-color {var} {c}\n" for c, vs in GROUPS.items() for var in vs)


DEFAULTS = {
    "seed": 1, "use-seed?": True, "narrowing-mechanism": "takeover", "takeover-strong?": False, "arrivals-a": 20, "arrival-years": 25,
    "emigration-rate": 0.045, "arrival-rate-b": 0.4, "mixed-weight": 0.5, "ambition-advantage": 2.0,
    "conflict-mortality": 0.05, "displace-chance": 0.4, "inheritance-share": 0.3, "elder-respect": 1.0, "status-effect": 0.5,
    "feast-share": 0.3, "bridewealth": 2, "adorn-daughters?": False, "gac-bride-share": 0.3, "fertility": 0.4,
    "outside-bride-chance": 0.5, "infant-burial": 0.4, "child-burial": 0.6, "founding-households": 20, "max-households": 70,
    "climate-shock?": True, "pasture-productivity": 1.0, "exchange-reach": 1.0, "index-level": "B",
    "per-phase-weights?": True, "genomes-per-phase": 11, "sample-like-paper?": False,
    "weights-from-all-graves?": False,
}

SLIDERS = {
    "seed": (1, 1000, 1), "arrivals-a": (0, 40, 1), "arrival-years": (1, 100, 1), "emigration-rate": (0, 0.1, 0.005),
    "arrival-rate-b": (0, 3, 0.1), "mixed-weight": (0, 1, 0.1), "ambition-advantage": (0, 3, 0.1),
    "conflict-mortality": (0, 0.3, 0.01), "displace-chance": (0, 1, 0.05), "inheritance-share": (0, 1, 0.05),
    "elder-respect": (0, 3, 0.1), "status-effect": (0, 1, 0.05), "feast-share": (0, 1, 0.05), "bridewealth": (0, 10, 0.5),
    "gac-bride-share": (0, 1, 0.05), "fertility": (0.1, 0.6, 0.01), "outside-bride-chance": (0, 1, 0.05),
    "infant-burial": (0, 1, 0.05), "child-burial": (0, 1, 0.05), "founding-households": (4, 40, 1), "max-households": (10, 150, 1),
    "pasture-productivity": (0.2, 2, 0.1), "exchange-reach": (0, 3, 0.1), "genomes-per-phase": (2, 50, 1),
}
UNITS = {"arrival-years": "years", "emigration-rate": "per year", "arrival-rate-b": "per year",
         "founding-households": "households", "max-households": "households", "arrivals-a": "households"}


def left_column():
    out, y = [], 10
    out.append(note(LEFT, y, 250, 200, START, 12)); y += 205
    out += [button(LEFT, y, 80, "setup", "setup"), button(LEFT + 85, y, 80, "go", "go", forever=True),
            button(LEFT + 170, y, 80, "100 years", "go-100-years")]; y += 50

    def head(text):
        nonlocal y
        lines = text.count("\n") + 1
        out.append(note(LEFT, y, 250, 20 * lines + 6, text)); y += 20 * lines + 8

    def add(var):
        nonlocal y
        d = DEFAULTS[var]
        if isinstance(d, bool):
            out.append(switch(LEFT, y, var, d)); y += 45
        elif isinstance(d, str):
            choices = MECHANISMS if var == "narrowing-mechanism" else ["B", "A"]
            out.append(chooser(LEFT, y, var, choices, choices.index(d))); y += 50
        else:
            lo, hi, st = SLIDERS[var]
            out.append(slider(LEFT, y, var, lo, hi, d, st, units=UNITS.get(var))); y += 55

    head("1. RUN")
    for v in ["seed", "use-seed?"]:
        add(v)
    head("2. WHICH MECHANISM narrows the family\nlines? (press setup after changing)")
    add("narrowing-mechanism")
    add("takeover-strong?")
    head("On: takeover and mixed use 20 arrivals,\nambition-advantage 2 and status-effect 0.5\n(not the three sliders below). Off: sliders.")
    for v in ["arrivals-a", "arrival-years", "ambition-advantage", "conflict-mortality",
              "displace-chance", "emigration-rate", "arrival-rate-b", "mixed-weight"]:
        add(v)
    head("3. FAMILIES AND STATUS: marriage,\nfeasts, achieved or inherited status")
    for v in ["inheritance-share", "elder-respect", "status-effect", "feast-share", "bridewealth", "adorn-daughters?",
              "gac-bride-share", "fertility", "outside-bride-chance", "infant-burial", "child-burial", "founding-households"]:
        add(v)
    head("4. LAND AND CLIMATE")
    for v in ["max-households", "climate-shock?", "pasture-productivity", "exchange-reach"]:
        add(v)
    head("5. GRAVES AND THE INDEX")
    for v in ["index-level", "per-phase-weights?", "genomes-per-phase", "sample-like-paper?"]:
        add(v)
    out.append(button(LEFT, y, 250, "export graves (CSV)", "export-graves")); y += 50
    head("6. BROKEN ON PURPOSE. On: child graves\nset the type weights too. Off is the rule.")
    add("weights-from-all-graves?")
    return out


def phase_pen(expr, scale_index):
    """Phase plot code: the model's value per closed phase, divided by its early-phase value."""
    return (f"plot-pen-reset if not empty? phase-results [ let e0 item {scale_index} first phase-results "
            f"if e0 > 0 [ foreach range length phase-results [ i -> plotxy i + 1 (item {scale_index} item i "
            f"phase-results) / e0 ] ] ]")


widgets = left_column() + [
    f'    <view x="{VIEW_X}" wrappingAllowedX="false" y="10" frameRate="30.0" minPycor="-{HALF_Y}" height="{VIEW_H}" '
    f'showTickCounter="true" patchSize="{float(PATCH)}" fontSize="9" wrappingAllowedY="false" width="{VIEW_W}" '
    f'maxPycor="{HALF_Y}" updateMode="1" maxPxcor="{HALF_X}" minPxcor="-{HALF_X}" tickCounterLabel="years since 2900 BCE"></view>',
    note(VIEW_X, VIEW_H + 20, VIEW_W, 330, COLOR_KEY, markdown=True),
    note(VIEW_X, VIEW_H + 355, VIEW_W, 150, PLOT_KEY, markdown=True),
    note(VIEW_X, VIEW_H + 510, VIEW_W, 330, TRY),
    monitor(RIGHT, 10, 130, "year (BCE)", "year"),
    monitor(RIGHT + 140, 10, 130, "phase", "obs-phase"),
    monitor(RIGHT + 280, 10, 120, "graves", "obs-graves"),
    monitor(RIGHT, 70, 130, "households", "obs-households"),
    monitor(RIGHT + 140, 70, 130, "people", "obs-people"),
    monitor(RIGHT + 280, 70, 120, "family lines (men)", "obs-lines"),
    monitor(RIGHT, 130, 200, "R1a-M417 share of men", "obs-m417-share", precision=2),
    monitor(RIGHT + 210, 130, 190, "adult Gini, last phase", "obs-adult-gini", precision=3),
    plot(RIGHT, 195, 400, 220, "family lines: share of men", "year (negative = BCE)", "share", [
        ("R1b-L151", ORANGE, "plotxy (0 - year) item 0 obs-clade-shares", 0),
        ("Q1b", YELLOW, "plotxy (0 - year) item 1 obs-clade-shares", 0),
        ("I2", MAGENTA, "plotxy (0 - year) item 2 obs-clade-shares", 0),
        ("R1a-M417", SKY, "plotxy (0 - year) item 3 obs-clade-shares", 0),
    ], xmin=-2900, xmax=-2300),
    plot(RIGHT, 420, 400, 220, "grave wealth by phase (early = 1)", "phase", "relative to early", [
        ("mean (model)", BLUE, phase_pen("mean", 1), 0),
        ("absolute Gini (model)", RED, phase_pen("abs", 3), 0),
        ("mean (paper)", GRAY,
         "plot-pen-reset foreach range 3 [ i -> plotxy i + 1 item i paper-wealth-mean / item 0 paper-wealth-mean ]", 2),
        ("absolute (paper)", BLACK,
         "plot-pen-reset foreach range 3 [ i -> plotxy i + 1 item i paper-abs / item 0 paper-abs ]", 2),
    ], ymax=3, xmax=3.5),
    plot(RIGHT, 645, 400, 220, "ages of the buried by phase (%)", "phase", "% of graves", [
        ("infans", ORANGE, "plot-pen-reset foreach range length phase-results [ i -> plotxy i + 1 item 0 item 4 item i phase-results ]", 0),
        ("juvenis", GREEN, "plot-pen-reset foreach range length phase-results [ i -> plotxy i + 1 item 1 item 4 item i phase-results ]", 0),
        ("adultus", BLUE, "plot-pen-reset foreach range length phase-results [ i -> plotxy i + 1 item 2 item 4 item i phase-results ]", 0),
        ("maturus", BROWN, "plot-pen-reset foreach range length phase-results [ i -> plotxy i + 1 item 3 item 4 item i phase-results ]", 0),
        ("paper (Fig. 10)", GRAY, "plot-pen-reset foreach range 3 [ i -> foreach item i paper-age-shares [ v -> plotxy i + 1 v ] ]", 2),
    ], ymax=60, xmax=3.5),
]

SHAPES = """    <shape name="house" rotatable="false" editableColorIndex="0">
      <rectangle endX="255" startY="120" marked="true" color="-1920102913" endY="285" startX="45" filled="true"></rectangle>
      <rectangle endX="180" startY="210" marked="false" color="255" endY="285" startX="120" filled="true"></rectangle>
      <polygon color="-1920102913" filled="true" marked="true"><point x="15" y="120"></point><point x="150" y="15"></point><point x="285" y="120"></point></polygon>
      <line endX="285" startY="120" marked="false" color="255" endY="120" startX="15"></line>
    </shape>
    <shape name="default" rotatable="true" editableColorIndex="0">
      <polygon color="-1920102913" filled="true" marked="true"><point x="150" y="5"></point><point x="40" y="250"></point><point x="150" y="205"></point><point x="260" y="250"></point></polygon>
    </shape>
"""

LINK_SHAPE = """    <shape name="default" curviness="0.0">
      <lines>
        <line x="-0.2" visible="false"><dash value="0.0"></dash><dash value="1.0"></dash></line>
        <line x="0.0" visible="true"><dash value="1.0"></dash><dash value="0.0"></dash></line>
        <line x="0.2" visible="false"><dash value="0.0"></dash><dash value="1.0"></dash></line>
      </lines>
      <indicator>
        <shape name="link direction" rotatable="true" editableColorIndex="0">
          <line endX="90" startY="150" marked="true" color="-1920102913" endY="180" startX="150"></line>
          <line endX="210" startY="150" marked="true" color="-1920102913" endY="180" startX="150"></line>
        </shape>
      </indicator>
    </shape>
"""

METRICS = [
    "state-summary", "claim-wealth", "claim-ages", "m417-share-of-male-graves 2900 2600",
    "m417-share-of-male-graves 2600 2300", "m417-2475", "early-line-male-graves 2850 2800",
    "early-line-male-graves 2750 2725", "lineage-wealth-rbc", "adna-sample genomes-per-phase", "small-sample-rbc 6",
    "reproductive-advantage", "richest-late-child-female?", "probe",
]


def value(v):
    if isinstance(v, bool):
        return str(v).lower()
    if isinstance(v, str):
        return f"&quot;{v}&quot;"
    return str(v)


def experiment(name, seeds, metrics=METRICS, ticks=600, setup="setup", go="go", **over):
    ms = "\n".join(f"        <metric>{escape(m)}</metric>" for m in metrics)
    settings = dict(DEFAULTS)
    for k, v in over.items():
        settings[k.replace("Q", "?").replace("_", "-")] = v
    settings.pop("seed")
    cs = "\n".join(
        f'        <enumeratedValueSet variable="{k}"><value value="{value(v)}"></value></enumeratedValueSet>'
        for k, v in settings.items())
    return (
        f'    <experiment name="{name}" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" '
        f'timeLimit="{ticks}">\n      <setup>{escape(setup)}</setup>\n      <go>{escape(go)}</go>\n'
        f"      <metrics>\n{ms}\n      </metrics>\n      <constants>\n{cs}\n"
        f'        <steppedValueSet variable="seed" first="{seeds[0]}" step="1" last="{seeds[1]}"></steppedValueSet>\n'
        "      </constants>\n    </experiment>"
    )


experiments = [experiment(f"claims-{m}", (1, 20), narrowing_mechanism=m) for m in MECHANISMS[:3]]
experiments += [experiment("claims-takeover-adorn", (1, 20), narrowing_mechanism="takeover", adorn_daughtersQ=True)]
experiments += [experiment(f"determinism-{m}", (1, 3), narrowing_mechanism=m) for m in MECHANISMS[:3]]
experiments += [experiment("fixture", (1, 1), metrics=["fixture-results"], ticks=1)]


def build():
    doc = (
        '<?xml version="1.0" encoding="utf-8"?>\n<model version="NetLogo 7.0.4" snapToGrid="false">\n'
        "  <code><![CDATA[" + read("code.nls") + "\n" + color_lines() + "]]></code>\n  <widgets>\n" +
        "\n".join(widgets) + "\n  </widgets>\n"
        "  <info><![CDATA[" + read("info-body.md") + "]]></info>\n  <turtleShapes>\n" + SHAPES +
        "  </turtleShapes>\n  <linkShapes>\n" + LINK_SHAPE + "  </linkShapes>\n"
        "  <previewCommands>setup repeat 300 [ go ]</previewCommands>\n"
        "  <experiments>\n" + "\n".join(experiments) + "\n  </experiments>\n</model>\n"
    )
    out = here / "corded-ware.nlogox"
    out.write_text(doc, encoding="utf-8", newline="\n")
    print("wrote", out, len(doc))


if __name__ == "__main__":
    build()
