"""Build cap-theorem.nlogox from src/: code.nls, info-body.md and the widgets, shapes and experiments below.
Run from anywhere: python tools/build_model.py
"""
import math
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


def slider(x, y, var, lo, hi, default, step, w=230, units=None):
    u = f" units={quoteattr(units)}" if units else ""
    return (
        f'    <slider x="{x}" step="{step}" y="{y}" max="{hi}" width="{w}" display={quoteattr(var)} height="50" '
        f'min="{lo}" direction="Horizontal" default="{float(default)}" variable={quoteattr(var)}{u}></slider>'
    )


def chooser(x, y, var, choices, current=0, w=230):
    cs = "\n".join(f'      <choice type="string" value={quoteattr(c)}></choice>' for c in choices)
    return (
        f'    <chooser x="{x}" y="{y}" height="45" variable={quoteattr(var)} current="{current}" width="{w}" '
        f"display={quoteattr(var)}>\n{cs}\n    </chooser>"
    )


def switch(x, y, var, on, w=230):
    return (
        f'    <switch x="{x}" y="{y}" height="40" on="{str(on).lower()}" variable={quoteattr(var)} width="{w}" '
        f"display={quoteattr(var)}></switch>"
    )


def monitor(x, y, w, display, code, precision=0):
    return (
        f'    <monitor x="{x}" precision="{precision}" y="{y}" height="60" fontSize="11" width="{w}" '
        f"display={quoteattr(display)}>{escape(code)}</monitor>"
    )


def note(x, y, w, h, text, size=11, md=False):
    return (
        f'    <note x="{x}" y="{y}" backgroundDark="0" fontSize="{size}" width="{w}" markdown="{str(md).lower()}" height="{h}" '
        f'textColorDark="-1" textColorLight="-16777216" backgroundLight="0">{escape(text)}</note>'
    )


def plot(x, y, w, h, name, xlabel, ylabel, pens, ymax=10, setup=""):
    pen_xml = "\n".join(
        f'      <pen interval="1.0" mode="{mode}" display={quoteattr(label)} color="{color}" legend="true">'
        f"<setup></setup><update>{escape(code)}</update></pen>"
        for label, color, code, mode in pens
    )
    return (
        f'    <plot x="{x}" autoPlotX="true" yMax="{float(ymax)}" autoPlotY="true" yAxis={quoteattr(ylabel)} y="{y}" '
        f'xMin="0.0" height="{h}" legend="true" xMax="100.0" yMin="0.0" width="{w}" xAxis={quoteattr(xlabel)} '
        f"display={quoteattr(name)}>\n      <setup>{escape(setup)}</setup>\n      <update></update>\n{pen_xml}\n    </plot>"
    )


GREEN, RED, ORANGE, BLUE, GRAY, PINK, VIOLET = -10899396, -2674135, -955883, -13345367, -7500403, -2064490, -8630108

START = (
    "START HERE. Five computers (replicas) each keep a copy of one number, x. "
    "The people around them (clients) read x and change it. The moving dots are messages.\n"
    "Press setup, then go. Then follow TRY THIS under the picture."
)
LEFT, VIEW_X, RIGHT = 10, 250, 790
PATCH, HALF = 16, 16
VIEW = (2 * HALF + 1) * PATCH  # 528

widgets = [
    note(LEFT, 10, 230, 130, START, 12),
    button(LEFT, 145, 110, "setup", "setup"),
    button(LEFT + 120, 145, 110, "go", "go", forever=True),
    note(LEFT, 195, 230, 35, "1. THE SYSTEM\n(press setup after changing these)"),
    slider(LEFT, 230, "num-replicas", 3, 7, 5, 1),
    slider(LEFT, 285, "clients-per-replica", 1, 3, 2, 1),
    slider(LEFT, 340, "seed", 1, 1000, 1, 1),
    note(LEFT, 400, 230, 75, "2. THE CHOICE. When a replica can't reach the others:\nAP = answer anyway from its own copy.\nCP = refuse unless a majority agrees."),
    chooser(LEFT, 475, "policy", ["AP", "CP"], 0),
    note(LEFT, 530, 230, 20, "3. THE NETWORK"),
    button(LEFT, 550, 110, "cut the network", "cut-network"),
    button(LEFT + 120, 550, 110, "heal", "heal-network"),
    slider(LEFT, 595, "minority-size", 1, 3, 2, 1, units="replicas"),
    note(LEFT, 650, 230, 50, "Extra, with a mouse: press this, then drag a line across the links you want to cut."),
    button(LEFT, 700, 230, "draw a cut (drag in the view)", "draw-cut", forever=True),
    switch(LEFT, 745, "scripted-partition?", False),
    slider(LEFT, 790, "cut-at", 0, 5000, 300, 10, units="ticks"),
    slider(LEFT, 845, "heal-at", 0, 5000, 700, 10, units="ticks"),
    note(LEFT, 905, 230, 35, "4. THE TRAFFIC (fine as they are;\nfor the curious)"),
    slider(LEFT, 940, "request-rate", 0, 0.3, 0.05, 0.01, units="per tick"),
    slider(LEFT, 995, "write-share", 0, 1, 0.3, 0.05),
    slider(LEFT, 1050, "link-delay", 1, 20, 6, 1, units="ticks"),
    slider(LEFT, 1105, "timeout", 5, 100, 30, 1, units="ticks"),
    slider(LEFT, 1160, "sync-every", 5, 100, 20, 5, units="ticks"),
    f'    <view x="{VIEW_X}" wrappingAllowedX="false" y="10" frameRate="20.0" minPycor="-{HALF}" height="{VIEW}" '
    f'showTickCounter="true" patchSize="{float(PATCH)}" fontSize="13" wrappingAllowedY="false" width="{VIEW}" '
    f'maxPycor="{HALF}" updateMode="1" maxPxcor="{HALF}" minPxcor="-{HALF}" tickCounterLabel="ticks"></view>',
    note(VIEW_X, VIEW + 20, VIEW, 150,
         "| What you see | Means |\n|---|---|\n"
         "| Same color on two replicas | Same value of x |\n"
         "| Dot: blue / orange | A read or ask / a write |\n"
         "| Dot: green / red / gray | OK / refused / catch-up |\n"
         "| Client flashes green / yellow / red X | Answered / answered out of date (stale) / refused |\n"
         "| Red dashes / red x | A cut link / a message lost on it |", md=True),
    note(VIEW_X, VIEW + 180, VIEW, 340,
         "TRY THIS\n\n"
         "1. Watch it work. setup, go. Every replica has the same color, every client flashes green.\n\n"
         "2. Cut it (policy = AP). Press cut the network. The two sides change color on their own. "
         "Watch stale reads climb while refused stays at 0. Every client gets an answer, but some answers are out of date.\n\n"
         "3. Heal it. Press heal. The newest value wins and its color spreads; the other side's changes are simply "
         "overwritten. See ticks to converge.\n\n"
         "4. Now CP. Set policy to CP, setup, go, cut again. Clients on the small side get red X's. Stale reads stay at 0. "
         "No wrong answers, but some clients get no answer at all. That is the trade.\n\n"
         "5. Leave the network whole. Run AP, then CP, without cutting, and compare the response-time plot. "
         "With no cut you can have both; CP pays in waiting. AP is a little stale even now, and it has lost writes: "
         "an OK'd write overwritten by someone who never saw it. CP has none.\n\n"
         "6. Play. Try minority-size 1, or num-replicas 4 (why does a 2-2 cut stop CP everywhere?). "
         "With a mouse, use draw a cut to make islands or a partial cut."),
    monitor(RIGHT, 10, 300, "the network is", "phase-name"),
    monitor(RIGHT, 75, 145, "answered", "answered"),
    monitor(RIGHT + 155, 75, 145, "refused", "refused"),
    monitor(RIGHT, 140, 145, "stale reads", "stale-reads"),
    monitor(RIGHT + 155, 140, 145, "lost writes", "lost-writes"),
    monitor(RIGHT, 205, 145, "replicas that disagree", "disagreeing"),
    monitor(RIGHT + 155, 205, 145, "ticks to converge", "converge-shown"),
    plot(RIGHT, 275, 300, 170, "requests answered and refused", "ticks", "per 20 ticks", [
        ("answered", GREEN, "if ticks > 0 and ticks mod 20 = 0 [ plotxy ticks recent-answered ]", 0),
        ("refused", RED, "if ticks > 0 and ticks mod 20 = 0 [ plotxy ticks recent-refused ]", 0),
    ]),
    plot(RIGHT, 450, 300, 170, "stale reads", "ticks", "total", [
        ("before the cut", BLUE, "plot item 0 stale-by-phase", 0),
        ("during the cut", RED, "plot item 1 stale-by-phase", 0),
        ("after healing", GREEN, "plot item 2 stale-by-phase", 0),
    ]),
    plot(RIGHT, 625, 300, 170, "replicas that disagree", "ticks", "replicas", [
        ("network cut", PINK, "plot ifelse-value phase = 1 [ count replicas - 1 ] [ 0 ]", 1),
        ("disagreeing", VIOLET, "plot disagreeing", 0),
    ], ymax=4),
    plot(RIGHT, 800, 300, 170, "response time", "ticks", "ticks to answer", [
        ("AP", ORANGE, "if ticks > 0 and ticks mod 20 = 0 and policy = \"AP\" [ plotxy ticks recent-resp plot-pen-down ]", 0),
        ("CP", BLUE, "if ticks > 0 and ticks mod 20 = 0 and policy = \"CP\" [ plotxy ticks recent-resp plot-pen-down ]", 0),
    ], ymax=30, setup='foreach [ "AP" "CP" ] [ p -> set-current-plot-pen p plot-pen-up ]'),
    monitor(RIGHT, 975, 145, "mean response time", "mean-response", 1),
    button(RIGHT + 155, 985, 145, "clear plots", "clear-all-plots"),
]


def pts(points):
    return "".join(f'<point x="{round(x)}" y="{round(y)}"></point>' for x, y in points)


def ellipse(cx, cy, rx, ry, n=24):
    return [(cx + rx * math.cos(2 * math.pi * i / n), cy + ry * math.sin(2 * math.pi * i / n)) for i in range(n)]


MARKED = '-1920102913'
shapes = [
    # a database drum: body, rounded bottom, top face with a dark rim
    '    <shape name="database" rotatable="false" editableColorIndex="0">\n'
    f'      <rectangle endX="255" startY="60" marked="true" color="{MARKED}" endY="240" startX="45" filled="true"></rectangle>\n'
    f'      <polygon color="{MARKED}" filled="true" marked="true">{pts(ellipse(150, 240, 105, 35))}</polygon>\n'
    f'      <polygon color="{MARKED}" filled="true" marked="true">{pts(ellipse(150, 60, 105, 35))}</polygon>\n'
    f'      <polygon color="255" filled="false" marked="false">{pts(ellipse(150, 60, 105, 35))}</polygon>\n'
    f'      <polygon color="255" filled="false" marked="false">{pts([(150 + 105 * math.cos(math.pi * i / 12), 150 + 35 * math.sin(math.pi * i / 12)) for i in range(13)])}</polygon>\n'
    '    </shape>\n',
    '    <shape name="person" rotatable="false" editableColorIndex="0">\n'
    f'      <circle x="110" y="5" marked="true" color="{MARKED}" diameter="80" filled="true"></circle>\n'
    f'      <polygon color="{MARKED}" filled="true" marked="true">{pts([(105, 90), (120, 195), (90, 285), (105, 300), (135, 300), (150, 225), (165, 300), (195, 300), (210, 285), (180, 195), (195, 90)])}</polygon>\n'
    f'      <rectangle endX="172" startY="79" marked="true" color="{MARKED}" endY="94" startX="127" filled="true"></rectangle>\n'
    f'      <polygon color="{MARKED}" filled="true" marked="true">{pts([(195, 90), (240, 150), (225, 180), (165, 105)])}</polygon>\n'
    f'      <polygon color="{MARKED}" filled="true" marked="true">{pts([(105, 90), (60, 150), (75, 180), (135, 105)])}</polygon>\n'
    '    </shape>\n',
    '    <shape name="none" rotatable="false" editableColorIndex="0">\n    </shape>\n',
    '    <shape name="dot" rotatable="false" editableColorIndex="0">\n'
    f'      <circle x="90" y="90" marked="true" color="{MARKED}" diameter="120" filled="true"></circle>\n'
    '    </shape>\n',
    '    <shape name="x" rotatable="false" editableColorIndex="0">\n'
    f'      <polygon color="{MARKED}" filled="true" marked="true">{pts([(270, 75), (225, 30), (30, 225), (75, 270)])}</polygon>\n'
    f'      <polygon color="{MARKED}" filled="true" marked="true">{pts([(30, 75), (75, 30), (270, 225), (225, 270)])}</polygon>\n'
    '    </shape>\n',
    '    <shape name="default" rotatable="true" editableColorIndex="0">\n'
    f'      <polygon color="{MARKED}" filled="true" marked="true">{pts([(150, 5), (40, 250), (150, 205), (260, 250)])}</polygon>\n'
    '    </shape>\n',
]


def link_shape(name, dashes):
    ds = "".join(f'<dash value="{d}"></dash>' for d in dashes)
    return (
        f'    <shape name="{name}" curviness="0.0">\n      <lines>\n'
        '        <line x="-0.2" visible="false"><dash value="0.0"></dash><dash value="1.0"></dash></line>\n'
        f'        <line x="0.0" visible="true">{ds}</line>\n'
        '        <line x="0.2" visible="false"><dash value="0.0"></dash><dash value="1.0"></dash></line>\n'
        "      </lines>\n      <indicator>\n"
        '        <shape name="link direction" rotatable="true" editableColorIndex="0">\n'
        f'          <line endX="90" startY="150" marked="true" color="{MARKED}" endY="180" startX="150"></line>\n'
        f'          <line endX="210" startY="150" marked="true" color="{MARKED}" endY="180" startX="150"></line>\n'
        "        </shape>\n      </indicator>\n    </shape>\n"
    )


METRICS = [
    "answered", "refused", "stale-reads", "reads-answered", "lost-writes", "refused-minority", "refused-majority",
    "answered-by-phase", "refused-by-phase", "reads-by-phase", "stale-by-phase", "partition-stale-fraction",
    "window-reads", "window-stale", "window-stale-fraction", "mean-response", "converge-ticks", "length w-issued",
    "replica-states", "rng-probe",
]


def experiment(name, policies, scripted, seeds, ticks=1000):
    ms = "\n".join(f"        <metric>{escape(m)}</metric>" for m in METRICS)
    pol = "".join(f'<value value="&quot;{p}&quot;"></value>' for p in policies)
    return (
        f'    <experiment name="{name}" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="{ticks}">\n'
        "      <setup>setup</setup>\n      <go>go</go>\n"
        f"      <metrics>\n{ms}\n      </metrics>\n      <constants>\n"
        f'        <enumeratedValueSet variable="policy">{pol}</enumeratedValueSet>\n'
        f'        <enumeratedValueSet variable="scripted-partition?"><value value="{str(scripted).lower()}"></value></enumeratedValueSet>\n'
        f'        <steppedValueSet variable="seed" first="{seeds[0]}" step="1" last="{seeds[1]}"></steppedValueSet>\n'
        "      </constants>\n    </experiment>"
    )


# The claims' run sets and the determinism set.
experiments = [
    experiment("claims-ap-cut", ["AP"], True, (1, 20)),
    experiment("claims-cp-cut", ["CP"], True, (1, 20)),
    experiment("claims-ap-whole", ["AP"], False, (1, 20)),
    experiment("claims-cp-whole", ["CP"], False, (1, 20)),
    experiment("determinism", ["AP", "CP"], True, (1, 3)),
]


def build():
    doc = (
        '<?xml version="1.0" encoding="utf-8"?>\n<model version="NetLogo 7.0.4" snapToGrid="false">\n'
        "  <code><![CDATA[" + read("code.nls") + "]]></code>\n  <widgets>\n" + "\n".join(widgets) + "\n  </widgets>\n"
        "  <info><![CDATA[" + read("info-body.md") + "]]></info>\n  <turtleShapes>\n" + "".join(shapes) +
        "  </turtleShapes>\n  <linkShapes>\n" + link_shape("default", [1.0, 0.0]) + link_shape("cut", [3.0, 3.0]) +
        "  </linkShapes>\n  <previewCommands>setup set scripted-partition? true set cut-at 100 repeat 250 [ go ]</previewCommands>\n"
        "  <experiments>\n" + "\n".join(experiments) + "\n  </experiments>\n</model>\n"
    )
    out = here / "cap-theorem.nlogox"
    out.write_text(doc, encoding="utf-8", newline="\n")
    print("wrote", out, len(doc))


if __name__ == "__main__":
    build()
