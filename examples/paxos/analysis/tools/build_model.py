"""Build paxos.nlogox from src/: code.nls (with the shared network.nls pasted in),
info-body.md and the widgets, shapes and experiments below.
Run from anywhere: python tools/build_model.py
"""
import math
import pathlib
from xml.sax.saxutils import escape, quoteattr

here = pathlib.Path(__file__).resolve().parents[1]
src = here / "src"


def read(name):
    return (src / name).read_text(encoding="utf-8").replace("\r\n", "\n")


SHARED = here.parent / "distributed-shared" / "network.nls"
PLACE = ";; @shared network.nls\n"
BEGIN = ";; ---- shared: network.nls, do not edit here ----\n"
END = ";; ---- end of shared: network.nls ----\n"


def model_code():
    """The model's code, with the shared network code pasted in between the markers."""
    shared = SHARED.read_text(encoding="utf-8").replace("\r\n", "\n")
    c = read("code.nls")
    assert c.count(PLACE) == 1, "src/code.nls needs one line ';; @shared network.nls'"
    return c.replace(PLACE, BEGIN + shared + END)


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


def note(x, y, w, h, text, size=11):
    return (
        f'    <note x="{x}" y="{y}" backgroundDark="0" fontSize="{size}" width="{w}" markdown="false" height="{h}" '
        f'textColorDark="-1" textColorLight="-16777216" backgroundLight="0">{escape(text)}</note>'
    )


def plot(x, y, w, h, name, xlabel, ylabel, pens, ymax=10):
    pen_xml = "\n".join(
        f'      <pen interval="1.0" mode="0" display={quoteattr(label)} color="{color}" legend="true">'
        f"<setup></setup><update>{escape(code)}</update></pen>"
        for label, color, code in pens
    )
    return (
        f'    <plot x="{x}" autoPlotX="true" yMax="{float(ymax)}" autoPlotY="true" yAxis={quoteattr(ylabel)} y="{y}" '
        f'xMin="0.0" height="{h}" legend="true" xMax="100.0" yMin="0.0" width="{w}" xAxis={quoteattr(xlabel)} '
        f"display={quoteattr(name)}>\n      <setup></setup>\n      <update></update>\n{pen_xml}\n    </plot>"
    )


# NetLogo colors as the file stores them (RGB as a signed integer)
YELLOW, PINK, VIOLET = -1184463, -2064490, -8630108
SKY, TURQUOISE, ORANGE, LIME, RED, GRAY = -13791810, -14835848, -955883, -10899396, -2674135, -7500403

START = (
    "START HERE. Friends are choosing a restaurant by message. The organizers at the top (proposers) "
    "suggest one; the friends in the middle (acceptors) vote; the friends at the bottom (learners) "
    "just want to know where to go. The moving dots are messages.\n"
    "Press setup, then go. Then follow TRY THIS under the picture."
)
LEFT, VIEW_X, RIGHT = 10, 250, 790
PATCH, HALF = 16, 16
VIEW = (2 * HALF + 1) * PATCH  # 528
SCENARIOS = ["none", "no majority", "minority cut", "leader crash", "amnesia"]

TRY = (
    "TRY THIS\n\n"
    "1. Watch one round. num-proposers 1, setup, go. Blue prepares go down, turquoise promises come back, "
    "orange accepts go down, green accepteds go up and on to the learners. The acceptors turn yellow: tacos is chosen.\n\n"
    "2. Lose messages. drop-chance 0.3, setup, go. Red x's. The proposer waits, gives up and tries a higher "
    "ballot (2A, 3A...). It still decides, and never decides twice.\n\n"
    "3. Crash voters. Press click a machine, then click acceptors: with two of five down it still decides; with three "
    "down it can't; restart one and it finishes. A crashed acceptor still remembers its promise: Paxos needs that.\n\n"
    "4. Two proposers. num-proposers 2, setup, go. Watch B: if tacos was already accepted, B's promises bring tacos "
    "back and B switches from pho to tacos. A late proposer must carry the decision forward.\n\n"
    "5. The duel that never ends. Turn on unlucky-timing?, setup, go. The ballot plot climbs forever and nothing is "
    "chosen, yet nothing is ever chosen twice. This is the FLP result (Info).\n\n"
    "6. A stable leader. Turn on stable-leader? too, setup, go. B waits for A, and A decides. Press crash the leader: "
    "after a silence B takes over and keeps A's choice.\n\n"
    "7. Cut the network. Leader off, unlucky off, setup, cut the network, go. B's side has two of five acceptors and "
    "can't decide; A's side does. heal: B carries tacos to the far learner.\n\n"
    "8. What if they forget? scenario amnesia, setup, go: one value. Now acceptors-forget? on, setup, go: two values, "
    "and the alarm. That is why acceptors must write their promises down.\n\n"
    "9. Play. Three proposers, seven acceptors, crash-chance, draw a cut. Can you get two values chosen without "
    "acceptors-forget?? (You can't.)"
)

widgets = [
    note(LEFT, 10, 230, 150, START, 12),
    button(LEFT, 165, 73, "setup", "setup"),
    button(LEFT + 78, 165, 73, "go", "go", forever=True),
    button(LEFT + 156, 165, 74, "go once", "go"),
    note(LEFT, 215, 230, 35, "1. THE MACHINES\n(press setup after changing these)"),
    slider(LEFT, 250, "num-proposers", 1, 3, 2, 1),
    slider(LEFT, 305, "num-acceptors", 3, 7, 5, 1),
    slider(LEFT, 360, "num-learners", 1, 3, 2, 1),
    slider(LEFT, 415, "seed", 1, 1000, 1, 1),
    note(LEFT, 475, 230, 50, "2. THE PROPOSERS. With a stable leader, only the first proposer that is up (and heard) runs ballots."),
    switch(LEFT, 525, "stable-leader?", False),
    chooser(LEFT, 570, "scenario", SCENARIOS, 0),
    switch(LEFT, 620, "show-ballots-on-dots?", False),
    note(LEFT, 670, 230, 20, "3. FAULTS YOU CAN CAUSE"),
    slider(LEFT, 690, "drop-chance", 0, 0.5, 0, 0.05),
    slider(LEFT, 745, "delay-chance", 0, 1, 0.2, 0.05),
    button(LEFT, 800, 230, "click a machine to crash or restart it", "click-crash", forever=True),
    button(LEFT, 845, 110, "crash the leader", "crash-leader"),
    button(LEFT + 120, 845, 110, "restart all", "restart-all"),
    slider(LEFT, 890, "crash-chance", 0, 0.01, 0, 0.001, units="per tick"),
    slider(LEFT, 945, "down-ticks", 10, 200, 50, 10, units="ticks"),
    switch(LEFT, 1000, "unlucky-timing?", False),
    switch(LEFT, 1045, "acceptors-forget?", False),
    note(LEFT, 1095, 230, 20, "4. THE NETWORK"),
    button(LEFT, 1115, 110, "cut the network", "cut-network"),
    button(LEFT + 120, 1115, 110, "heal", "heal-network"),
    slider(LEFT, 1160, "minority-size", 1, 3, 2, 1, units="acceptors"),
    button(LEFT, 1215, 230, "draw a cut (drag in the view)", "net-draw-cut", forever=True),
    note(LEFT, 1265, 230, 35, "5. TIMING (fine as they are;\nfor the curious)"),
    slider(LEFT, 1300, "link-delay", 1, 20, 5, 1, units="ticks"),
    slider(LEFT, 1355, "max-extra-delay", 1, 30, 10, 1, units="ticks"),
    slider(LEFT, 1410, "retry-timeout", 10, 200, 60, 5, units="ticks"),
    slider(LEFT, 1465, "leader-timeout", 10, 200, 40, 5, units="ticks"),
    slider(LEFT, 1520, "heartbeat-every", 5, 50, 10, 5, units="ticks"),
    slider(LEFT, 1575, "start-spread", 0, 50, 10, 1, units="ticks"),
    slider(LEFT, 1630, "restart-at", 0, 5000, 1000, 10, units="ticks"),
    slider(LEFT, 1685, "heal-at", 0, 5000, 600, 10, units="ticks"),
    slider(LEFT, 1740, "crash-at", 0, 5000, 60, 10, units="ticks"),
    f'    <view x="{VIEW_X}" wrappingAllowedX="false" y="10" frameRate="20.0" minPycor="-{HALF}" height="{VIEW}" '
    f'showTickCounter="true" patchSize="{float(PATCH)}" fontSize="10" wrappingAllowedY="false" width="{VIEW}" '
    f'maxPycor="{HALF}" updateMode="1" maxPxcor="{HALF}" minPxcor="-{HALF}" tickCounterLabel="ticks"></view>',
    note(VIEW_X, VIEW + 20, VIEW, 95,
         "Dots: blue = prepare, turquoise = promise (phase 1); orange = accept, green = accepted (phase 2); "
         "red = rejected; gray = a leader's heartbeat. A red x is a lost message.\n"
         "A ballot like 3A is proposer A's third try; 3B beats 3A, and 4A beats 3C. A machine's color is the "
         "restaurant it holds: yellow tacos, pink pho, violet pizza; gray = none yet; dark = crashed."),
    note(VIEW_X, VIEW + 125, VIEW, 470, TRY),
    monitor(RIGHT, 10, 300, "chosen", "chosen-text"),
    monitor(RIGHT, 75, 145, "values chosen", "values-chosen"),
    monitor(RIGHT + 155, 75, 145, "decided at tick", "decided-at"),
    monitor(RIGHT, 140, 145, "learners who know", "learners-who-know"),
    monitor(RIGHT + 155, 140, 145, "highest ballot", "highest-ballot"),
    monitor(RIGHT, 205, 145, "rounds started", "rounds-started"),
    monitor(RIGHT + 155, 205, 145, "messages lost", "messages-lost"),
    monitor(RIGHT, 270, 300, "leader", "leader-name"),
    plot(RIGHT, 340, 300, 190, "ballot rounds", "ticks", "round", [
        ("A", YELLOW, "plot round-of 1"),
        ("B", PINK, "plot round-of 2"),
        ("C", VIOLET, "plot round-of 3"),
    ], ymax=5),
    plot(RIGHT, 535, 300, 170, "acceptors holding each value", "ticks", "acceptors", [
        ("tacos", YELLOW, 'plot holding "tacos"'),
        ("pho", PINK, 'plot holding "pho"'),
        ("pizza", VIOLET, 'plot holding "pizza"'),
    ], ymax=5),
    plot(RIGHT, 710, 300, 190, "messages in flight", "ticks", "messages", [
        ("prepare", SKY, 'plot in-flight "prepare"'),
        ("promise", TURQUOISE, 'plot in-flight "promise"'),
        ("accept", ORANGE, 'plot in-flight "accept"'),
        ("accepted", LIME, 'plot in-flight "accepted"'),
        ("rejected", RED, 'plot in-flight "rejected"'),
        ("heartbeat", GRAY, 'plot in-flight "heartbeat"'),
    ], ymax=10),
]


def pts(points):
    return "".join(f'<point x="{round(x)}" y="{round(y)}"></point>' for x, y in points)


MARKED = '-1920102913'
shapes = [
    # a ledger: an open book with ruled lines
    '    <shape name="ledger" rotatable="false" editableColorIndex="0">\n'
    f'      <polygon color="{MARKED}" filled="true" marked="true">{pts([(20, 60), (145, 80), (145, 260), (20, 240)])}</polygon>\n'
    f'      <polygon color="{MARKED}" filled="true" marked="true">{pts([(155, 80), (280, 60), (280, 240), (155, 260)])}</polygon>\n'
    + "".join(f'      <line endX="125" startY="{y}" marked="false" color="255" endY="{y + 12}" startX="40"></line>\n' for y in (100, 135, 170, 205))
    + "".join(f'      <line endX="260" startY="{y + 12}" marked="false" color="255" endY="{y}" startX="175"></line>\n' for y in (100, 135, 170, 205))
    + '    </shape>\n',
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
    "decision-tick", "values-chosen", "length chosen-ballots", "chosen-list", "learner-mismatches", "max-round",
    "snap-round", "rounds-started", "rounds-started-by", "rounds-won", "b-chosen-before-heal?",
    "a-value-chosen-before-heal?", "b-value-chosen?", "small-learner-learned", "small-learner-tick",
    "msgs-sent", "messages-lost", "machine-states", "rng-probe",
]

# The settings every claim starts from.
DEFAULTS = {
    "num-proposers": 2, "num-acceptors": 5, "num-learners": 2, "stable-leader?": False, "scenario": "none",
    "show-ballots-on-dots?": False, "drop-chance": 0, "delay-chance": 0.2, "crash-chance": 0, "down-ticks": 50,
    "unlucky-timing?": False, "acceptors-forget?": False, "minority-size": 2, "link-delay": 5,
    "max-extra-delay": 10, "retry-timeout": 60, "leader-timeout": 40, "heartbeat-every": 10, "start-spread": 10,
    "restart-at": 1000, "heal-at": 600, "crash-at": 60,
}


def value(v):
    if isinstance(v, bool):
        return str(v).lower()
    if isinstance(v, str):
        return f"&quot;{v}&quot;"
    return str(v)


def experiment(name, ticks, seeds, **over):
    ms = "\n".join(f"        <metric>{escape(m)}</metric>" for m in METRICS)
    settings = dict(DEFAULTS)
    for k, v in over.items():
        settings[k.replace("Q", "?").replace("_", "-")] = v
    cs = "\n".join(
        f'        <enumeratedValueSet variable="{k}"><value value="{value(v)}"></value></enumeratedValueSet>'
        for k, v in settings.items()
    )
    return (
        f'    <experiment name="{name}" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="{ticks}">\n'
        "      <setup>setup</setup>\n      <go>go</go>\n"
        f"      <metrics>\n{ms}\n      </metrics>\n      <constants>\n{cs}\n"
        f'        <steppedValueSet variable="seed" first="{seeds[0]}" step="1" last="{seeds[1]}"></steppedValueSet>\n'
        "      </constants>\n    </experiment>"
    )


# The claims' run sets and the determinism sets.
SETS = {
    "p1-stress": (3000, dict(num_proposers=3, drop_chance=0.2, delay_chance=0.3, crash_chance=0.002, down_ticks=50)),
    "p2-duel-unlucky": (2000, dict(num_proposers=2, unlucky_timingQ=True)),
    "p3-duel-natural": (2000, dict(num_proposers=2)),
    "p4-leader-unlucky": (2000, dict(num_proposers=3, stable_leaderQ=True, unlucky_timingQ=True)),
    "p5-no-majority": (1500, dict(num_proposers=1, scenario="no majority")),
    "p6-minority-cut": (1200, dict(num_proposers=2, scenario="minority cut")),
    "p7-amnesia-off": (600, dict(num_proposers=2, scenario="amnesia", acceptors_forgetQ=False)),
    "p7-amnesia-on": (600, dict(num_proposers=2, scenario="amnesia", acceptors_forgetQ=True)),
}
experiments = [experiment(n, t, (1, 20), **o) for n, (t, o) in SETS.items()]
experiments += [experiment(f"determinism-{n.split('-')[0]}", SETS[n][0], (1, 3), **SETS[n][1])
                for n in ("p1-stress", "p2-duel-unlucky", "p6-minority-cut")]


def build():
    doc = (
        '<?xml version="1.0" encoding="utf-8"?>\n<model version="NetLogo 7.0.4" snapToGrid="false">\n'
        "  <code><![CDATA[" + model_code() + "]]></code>\n  <widgets>\n" + "\n".join(widgets) + "\n  </widgets>\n"
        "  <info><![CDATA[" + read("info-body.md") + "]]></info>\n  <turtleShapes>\n" + "".join(shapes) +
        "  </turtleShapes>\n  <linkShapes>\n" + link_shape("default", [1.0, 0.0]) + link_shape("cut", [3.0, 3.0]) +
        "  </linkShapes>\n  <previewCommands>setup repeat 45 [ go ]</previewCommands>\n"
        "  <experiments>\n" + "\n".join(experiments) + "\n  </experiments>\n</model>\n"
    )
    out = here / "paxos.nlogox"
    out.write_text(doc, encoding="utf-8", newline="\n")
    print("wrote", out, len(doc))


if __name__ == "__main__":
    build()
