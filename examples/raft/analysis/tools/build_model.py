"""Build raft.nlogox from src/: code.nls (with the shared network.nls pasted in),
info-body.md and the widgets, shapes and experiments below.
Run from anywhere: python tools/build_model.py
"""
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


def monitor(x, y, w, display, code, precision=0, h=60):
    return (
        f'    <monitor x="{x}" precision="{precision}" y="{y}" height="{h}" fontSize="11" width="{w}" '
        f"display={quoteattr(display)}>{escape(code)}</monitor>"
    )


def note(x, y, w, h, text, size=11):
    return (
        f'    <note x="{x}" y="{y}" backgroundDark="0" fontSize="{size}" width="{w}" markdown="false" height="{h}" '
        f'textColorDark="-1" textColorLight="-16777216" backgroundLight="0">{escape(text)}</note>'
    )


def plot(x, y, w, h, name, xlabel, ylabel, pens, ymax=10, legend=True):
    pen_xml = "\n".join(
        f'      <pen interval="1.0" mode="{mode}" display={quoteattr(label)} color="{color}" legend="true">'
        f"<setup></setup><update>{escape(code)}</update></pen>"
        for label, color, code, mode in pens
    )
    return (
        f'    <plot x="{x}" autoPlotX="true" yMax="{float(ymax)}" autoPlotY="true" yAxis={quoteattr(ylabel)} y="{y}" '
        f'xMin="0.0" height="{h}" legend="{str(legend).lower()}" xMax="100.0" yMin="0.0" width="{w}" xAxis={quoteattr(xlabel)} '
        f"display={quoteattr(name)}>\n      <setup></setup>\n      <update></update>\n{pen_xml}\n    </plot>"
    )


def argb(r, g, b):
    v = (255 << 24) | (r << 16) | (g << 8) | b
    return v - (1 << 32)


# NetLogo colors as the file stores them (RGB as a signed integer)
SKY, TURQUOISE, ORANGE, LIME, RED, MAGENTA, GRAY = -13791810, -14835848, -955883, -10899396, -2674135, -5825686, -3355444
SERVER_COLORS = [argb(46, 134, 193), argb(214, 137, 16), argb(39, 174, 96), argb(192, 57, 43), argb(142, 68, 173),
                 argb(22, 160, 133), argb(127, 140, 141)]

START = (
    "START HERE. Five friends keep one numbered list of plans in a group chat. Each phone (S1 to S5) holds its own "
    "copy. One friend organizes at a time: the leader. The others copy what it sends. The moving dots are messages; "
    "the table on the right of the picture is every phone's list.\n"
    "Press setup, then go. Then follow TRY THIS under the picture."
)
LEFT, VIEW_X = 10, 250
PATCH, HALF_X, HALF_Y = 12, 30, 16
VIEW_W, VIEW_H = (2 * HALF_X + 1) * PATCH, (2 * HALF_Y + 1) * PATCH  # 732 x 396
RIGHT = VIEW_X + VIEW_W + 12
SCENARIOS = ["none", "leader crash", "minority leader", "figure 8", "figure 8 (e)", "stale candidate"]

LEGEND = (
    "THE PICTURE. Left: the phones on a ring. Gold with a crown = leader; orange = candidate (asking for votes); "
    "blue-gray = follower; dark = crashed. The ring around a phone is its election timer: it shrinks, and turns orange "
    "just before the phone stands for election.\n"
    "Dots: blue = request vote; green = vote yes; red = vote no; orange = append entries (plans); small light gray = "
    "heartbeat; turquoise = append ok; magenta = append refused. A red x is a lost message.\n"
    "Right: each phone's list. The number in a box is the term the plan was added in, and the color goes with the "
    "term (1 green, 2 yellow, 3 blue, 4 pink...). A filled box is committed (safe); an open box is not yet."
)

TRY = (
    "TRY THIS\n\n"
    "1. Watch an election. setup, go. The rings shrink; the first to run out turns orange, sends blue requests, gets "
    "green votes and turns gold. Whoever waits least stands first.\n\n"
    "2. Watch plans spread. Orange dots carry plans out, turquoise replies come back. Open boxes fill in once the "
    "leader has a plan on a majority of phones: it is committed.\n\n"
    "3. Crash a follower. Press click a server, then click a follower. The leader goes on with four. Click it again: "
    "its list catches up.\n\n"
    "4. Crash the leader. Press crash the leader. Silence, a ring runs out, a new term, a new color in the table.\n\n"
    "5. Cut off the leader. Press cut off the leader. Two crowns, in two terms. The old leader's new boxes stay open: "
    "it can't commit. Press heal: it steps down, and its open boxes are replaced.\n\n"
    "6. Split votes. scenario leader crash, randomized-timeouts? off, delay-chance 0, setup, go. After the crash all "
    "four stand at once, every vote splits, and the term climbs forever. Turn randomized-timeouts? back on.\n\n"
    "7. Figure 8. scenario figure 8, setup, go: the term-2 plan (yellow 2) reaches three of five phones and is still "
    "replaced. Now turn on count-old-terms? and run it again: red alarm. Then try figure 8 (e).\n\n"
    "8. A stale candidate. scenario stale candidate, setup, go: one follower is cut off, then comes back with a high "
    "term and no recent plans. It can't win. Turn on vote-for-any-log? and run it again.\n\n"
    "9. Play. Seven servers, drop-chance 0.3, crash-chance, draw a cut. Can you make the alarm go off without a "
    "broken-rule switch? (You can't.)"
)

COLOR_KEY = (
    "COLOR KEY (in tools that color settings): blue = the servers and how Raft runs; lime = the work "
    "it is given; cyan = faults and the network; gray = scenarios, display and timing; red = broken on purpose "
    "(off is real Raft)."
)

# The series' color scheme: one color per settings group, NetLogo's color names.
GROUP_COLORS = {
    1: "blue", 2: "blue", 3: "lime", 4: "cyan", 5: "cyan", 6: "gray", 7: "red", 8: "gray",
}
GROUPS = {
    1: ["num-servers", "seed"],
    2: ["randomized-timeouts?", "election-timeout-min", "election-timeout-max", "heartbeat-every"],
    3: ["new-plan-every"],
    4: ["drop-chance", "delay-chance", "crash-chance", "down-ticks", "leader-crash-chance"],
    5: ["minority-size"],
    6: ["scenario", "show-terms-on-dots?"],
    7: ["count-old-terms?", "vote-for-any-log?"],
    8: ["link-delay", "max-extra-delay", "max-batch", "crash-at", "cut-at", "heal-at", "restart-at"],
}
COLORS = {var: GROUP_COLORS[g] for g, vs in GROUPS.items() for var in vs}


def color_lines():
    """One `; @widget-color <variable> <color>` line per colored setting (docs/widget-colors.md), at the end of the
    code. The series' scheme is the one in `GROUP_COLORS`."""
    return "".join(
        f"; @widget-color {var} {c}\n" for var, c in COLORS.items())


def left_column():
    """The settings, top to bottom; each group under a header note sized to its lines."""
    out, y = [], 10
    out.append(note(LEFT, y, 230, 170, START, 12)); y += 175
    out += [button(LEFT, y, 73, "setup", "setup"), button(LEFT + 78, y, 73, "go", "go", forever=True),
            button(LEFT + 156, y, 74, "go once", "go")]; y += 50

    def head(text):
        nonlocal y
        lines = text.count("\n") + 1
        out.append(note(LEFT, y, 230, 22 * lines + 4, text)); y += 22 * lines + 6

    def add(w, h):
        nonlocal y
        out.append(w(y)); y += h

    head("1. THE GROUP\n(press setup after changing these)")
    add(lambda y: slider(LEFT, y, "num-servers", 3, 7, 5, 1), 55)
    add(lambda y: slider(LEFT, y, "seed", 1, 1000, 1, 1), 60)
    head("2. ELECTIONS. Each phone waits a\nrandom time in this range, then stands.")
    add(lambda y: switch(LEFT, y, "randomized-timeouts?", True), 45)
    add(lambda y: slider(LEFT, y, "election-timeout-min", 20, 400, 100, 10, units="ticks"), 55)
    add(lambda y: slider(LEFT, y, "election-timeout-max", 20, 400, 200, 10, units="ticks"), 55)
    add(lambda y: slider(LEFT, y, "heartbeat-every", 5, 100, 50, 5, units="ticks"), 60)
    head("3. PLANS. A new plan reaches whoever\nthinks it leads, every so often.")
    add(lambda y: slider(LEFT, y, "new-plan-every", 0, 200, 40, 5, units="ticks"), 55)
    add(lambda y: button(LEFT, y, 230, "suggest a plan now", "suggest-plan"), 50)
    head("4. FAULTS YOU CAN CAUSE")
    add(lambda y: slider(LEFT, y, "drop-chance", 0, 0.5, 0, 0.05), 55)
    add(lambda y: slider(LEFT, y, "delay-chance", 0, 1, 0.2, 0.05), 55)
    add(lambda y: button(LEFT, y, 230, "click a server to crash or restart it", "click-crash", forever=True), 45)
    out.append(button(LEFT, y, 110, "crash the leader", "crash-leader"))
    add(lambda y: button(LEFT + 120, y, 110, "restart all", "restart-all"), 45)
    add(lambda y: slider(LEFT, y, "crash-chance", 0, 0.005, 0, 0.0005, units="per tick"), 55)
    add(lambda y: slider(LEFT, y, "down-ticks", 10, 500, 150, 10, units="ticks"), 55)
    add(lambda y: slider(LEFT, y, "leader-crash-chance", 0, 0.5, 0, 0.05, units="per plan"), 60)
    head("5. THE NETWORK")
    out.append(button(LEFT, y, 110, "cut off the leader", "cut-off-leader"))
    add(lambda y: button(LEFT + 120, y, 110, "heal", "heal-network"), 45)
    add(lambda y: slider(LEFT, y, "minority-size", 1, 3, 2, 1, units="servers"), 55)
    add(lambda y: button(LEFT, y, 230, "draw a cut (drag in the view)", "net-draw-cut", forever=True), 50)
    head("6. SCENARIOS (scripted stories)")
    add(lambda y: chooser(LEFT, y, "scenario", SCENARIOS, 0), 50)
    add(lambda y: switch(LEFT, y, "show-terms-on-dots?", False), 50)
    head("7. BROKEN ON PURPOSE. Each breaks one\nof Raft's rules. Off is real Raft.")
    add(lambda y: switch(LEFT, y, "count-old-terms?", False), 45)
    add(lambda y: switch(LEFT, y, "vote-for-any-log?", False), 50)
    head("8. TIMING (fine as they are;\nfor the curious)")
    for var, lo, hi, d, st, u in [("link-delay", 1, 20, 5, 1, "ticks"), ("max-extra-delay", 1, 30, 10, 1, "ticks"),
                                  ("max-batch", 1, 10, 4, 1, "entries"), ("crash-at", 0, 5000, 400, 10, "ticks"),
                                  ("cut-at", 0, 5000, 400, 10, "ticks"), ("heal-at", 0, 5000, 1000, 10, "ticks"),
                                  ("restart-at", 0, 2000, 300, 10, "ticks later")]:
        add(lambda y, var=var, lo=lo, hi=hi, d=d, st=st, u=u: slider(LEFT, y, var, lo, hi, d, st, units=u), 55)
    return out


widgets = left_column() + [
    f'    <view x="{VIEW_X}" wrappingAllowedX="false" y="10" frameRate="20.0" minPycor="-{HALF_Y}" height="{VIEW_H}" '
    f'showTickCounter="true" patchSize="{float(PATCH)}" fontSize="10" wrappingAllowedY="false" width="{VIEW_W}" '
    f'maxPycor="{HALF_Y}" updateMode="1" maxPxcor="{HALF_X}" minPxcor="-{HALF_X}" tickCounterLabel="ticks"></view>',
    note(VIEW_X, VIEW_H + 20, VIEW_W, 125, LEGEND),
    note(VIEW_X, VIEW_H + 150, VIEW_W, 52, COLOR_KEY),
    note(VIEW_X, VIEW_H + 207, VIEW_W, 400, TRY),
    monitor(RIGHT, 10, 300, "leader", "leader-text"),
    monitor(RIGHT, 75, 145, "highest term", "highest-term"),
    monitor(RIGHT + 155, 75, 145, "committed plans", "committed-count"),
    monitor(RIGHT, 140, 145, "elections held", "elections-held"),
    monitor(RIGHT + 155, 140, 145, "split votes", "split-terms"),
    monitor(RIGHT, 205, 145, "ticks without a leader", "ticks-without-leader"),
    monitor(RIGHT + 155, 205, 145, "messages lost", "messages-lost"),
    monitor(RIGHT, 270, 300, "safety alarms (should stay 0)", "safety-alarms"),
    monitor(RIGHT, 335, 145, "leaders in a term (max)", "max-leaders-in-term", h=50),
    monitor(RIGHT + 155, 335, 145, "logs mismatch", "lm-violations", h=50),
    monitor(RIGHT, 390, 145, "leader rewrote its log", "lao-violations", h=50),
    monitor(RIGHT + 155, 390, 145, "new leader lacks plans", "lc-violations", h=50),
    monitor(RIGHT, 445, 145, "commit clash", "commit-conflicts", h=50),
    monitor(RIGHT + 155, 445, 145, "calendar clash", "applied-conflicts", h=50),
    plot(RIGHT, 505, 300, 200, "term per server", "ticks", "term",
         [(f"S{i}", SERVER_COLORS[i - 1], f"plot term-of {i}", 0) for i in range(1, 8)], ymax=5),
    plot(RIGHT, 710, 300, 200, "commit index per server", "ticks", "index",
         [(f"S{i}", SERVER_COLORS[i - 1], f"plot commit-of {i}", 0) for i in range(1, 8)], ymax=5),
    plot(RIGHT, 915, 300, 160, "leaders per term", "term", "leaders",
         [("leaders", argb(212, 172, 13),
           "if ticks mod 10 = 0 [ plot-pen-reset foreach leaders-per-term [ p -> plotxy item 0 p item 1 p ] ]", 1)],
         ymax=2, legend=False),
    plot(RIGHT, 1080, 300, 220, "messages in flight", "ticks", "messages", [
        ("request vote", SKY, 'plot in-flight "vote?"', 0),
        ("vote yes", LIME, 'plot in-flight "vote yes"', 0),
        ("vote no", RED, 'plot in-flight "vote no"', 0),
        ("append", ORANGE, 'plot in-flight "append"', 0),
        ("heartbeat", GRAY, 'plot in-flight "heartbeat"', 0),
        ("append ok", TURQUOISE, 'plot in-flight "append ok"', 0),
        ("append no", MAGENTA, 'plot in-flight "append no"', 0),
    ], ymax=10),
]


def pts(points):
    return "".join(f'<point x="{round(x)}" y="{round(y)}"></point>' for x, y in points)


MARKED = '-1920102913'
def rgba(r, g, b):
    """A shape color as the file stores it: RGBA as a signed integer."""
    v = (r << 24) | (g << 16) | (b << 8) | 255
    return v - (1 << 32) if v >= (1 << 31) else v


SCREEN = str(rgba(28, 30, 36))
PHONE = (
    f'      <rectangle endX="230" startY="50" marked="true" color="{MARKED}" endY="295" startX="70" filled="true"></rectangle>\n'
    f'      <rectangle endX="210" startY="78" marked="false" color="{SCREEN}" endY="250" startX="90" filled="true"></rectangle>\n'
    f'      <circle x="137" y="257" marked="false" color="{SCREEN}" diameter="26" filled="true"></circle>\n'
)
shapes = [
    '    <shape name="phone" rotatable="false" editableColorIndex="0">\n' + PHONE + '    </shape>\n',
    '    <shape name="crown-phone" rotatable="false" editableColorIndex="0">\n' + PHONE +
    f'      <polygon color="{MARKED}" filled="true" marked="true">{pts([(70, 45), (70, 0), (110, 25), (150, 0), (190, 25), (230, 0), (230, 45)])}</polygon>\n'
    '    </shape>\n',
    '    <shape name="ring" rotatable="false" editableColorIndex="0">\n'
    f'      <circle x="0" y="0" marked="true" color="{MARKED}" diameter="300" filled="false"></circle>\n'
    f'      <circle x="8" y="8" marked="true" color="{MARKED}" diameter="284" filled="false"></circle>\n'
    '    </shape>\n',
    '    <shape name="box" rotatable="false" editableColorIndex="0">\n'
    f'      <rectangle endX="285" startY="15" marked="true" color="{MARKED}" endY="285" startX="15" filled="true"></rectangle>\n'
    '    </shape>\n',
    '    <shape name="box-open" rotatable="false" editableColorIndex="0">\n'
    + "".join(f'      <rectangle endX="{285 - d}" startY="{15 + d}" marked="true" color="{MARKED}" endY="{285 - d}" startX="{15 + d}" filled="false"></rectangle>\n'
              for d in (0, 10, 20))
    + '    </shape>\n',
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
    "max-leaders-in-term", "terms-with-leader", "highest-term", "elections-held", "split-terms", "committed-count",
    "lm-violations", "lao-violations", "lc-violations", "commit-conflicts", "applied-conflicts",
    "refused-appends", "overwritten", "leader-changes", "first-commit-tick", "ticks-without-leader",
    "crash-tick", "crash-term", "new-leader-tick", "downtime",
    "leader-at-cut?", "old-ci-cut", "old-ci-heal", "minority-committed?", "length minority-plans", "cut-committed",
    "heal-committed", "new-side-leader-tick", "two-leaders?", "converge-tick", "old-leader-role",
    "x-plan", "x-majority-tick", "x-lost-tick", "x-committed-everywhere?", "late-s5-led?", "phase",
    "stale-who", "term-at-heal", "after-heal-leader?", "stale-led?",
    "leader-crashes", "plans-offered", "msgs-sent", "messages-lost", "server-states", "rng-probe",
]

# The settings every claim starts from (one color per settings group).
DEFAULTS = {
    "num-servers": 5, "randomized-timeouts?": True, "election-timeout-min": 100, "election-timeout-max": 200,
    "heartbeat-every": 50, "new-plan-every": 40, "drop-chance": 0, "delay-chance": 0.2, "crash-chance": 0,
    "down-ticks": 150, "leader-crash-chance": 0, "minority-size": 2, "scenario": "none", "count-old-terms?": False, "vote-for-any-log?": False,
    "show-terms-on-dots?": False, "link-delay": 5, "max-extra-delay": 10, "max-batch": 4, "crash-at": 400,
    "cut-at": 400, "heal-at": 1000, "restart-at": 300,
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
# The R4 sets run 2500 ticks, not 2400, so the 2000 ticks after the crash (about tick 410) fit in the run.
SETS = {
    "r1-stress": (5000, dict(drop_chance=0.2, delay_chance=0.3, crash_chance=0.0005, down_ticks=150)),
    "r1b-heavy": (5000, dict(drop_chance=0.2, delay_chance=0.3, crash_chance=0.002, down_ticks=150)),
    "r1c-leader": (5000, dict(drop_chance=0.2, delay_chance=0.3, crash_chance=0.0005, down_ticks=150,
                              leader_crash_chance=0.1)),
    "r4a-fixed": (2500, dict(scenario="leader crash", randomized_timeoutsQ=False, delay_chance=0)),
    "r4b-random": (2500, dict(scenario="leader crash", randomized_timeoutsQ=True, delay_chance=0)),
    "r4c-narrow": (2500, dict(scenario="leader crash", randomized_timeoutsQ=True, delay_chance=0,
                              election_timeout_max=105)),
    "r5-minority": (1600, dict(scenario="minority leader")),
    "r6-fig8-kept": (1500, dict(scenario="figure 8", count_old_termsQ=False)),
    "r6-fig8-broken": (1500, dict(scenario="figure 8", count_old_termsQ=True)),
    "r6-fig8e-kept": (1500, dict(scenario="figure 8 (e)", count_old_termsQ=False)),
    "r7-stale-kept": (1600, dict(scenario="stale candidate", vote_for_any_logQ=False)),
    "r7-stale-broken": (1600, dict(scenario="stale candidate", vote_for_any_logQ=True)),
}
DET = ["r1-stress", "r5-minority", "r6-fig8-broken"]
experiments = [experiment(n, t, (1, 20), **o) for n, (t, o) in SETS.items()]
experiments += [experiment(f"determinism-{n.split('-')[0]}", SETS[n][0], (1, 3), **SETS[n][1]) for n in DET]


def build():
    doc = (
        '<?xml version="1.0" encoding="utf-8"?>\n<model version="NetLogo 7.0.4" snapToGrid="false">\n'
        "  <code><![CDATA[" + model_code() + color_lines() + "]]></code>\n  <widgets>\n" + "\n".join(widgets) +
        "\n  </widgets>\n"
        "  <info><![CDATA[" + read("info-body.md") + "]]></info>\n  <turtleShapes>\n" + "".join(shapes) +
        "  </turtleShapes>\n  <linkShapes>\n" + link_shape("default", [1.0, 0.0]) + link_shape("cut", [3.0, 3.0]) +
        "  </linkShapes>\n  <previewCommands>setup repeat 300 [ go ]</previewCommands>\n"
        "  <experiments>\n" + "\n".join(experiments) + "\n  </experiments>\n</model>\n"
    )
    out = here / "raft.nlogox"
    out.write_text(doc, encoding="utf-8", newline="\n")
    print("wrote", out, len(doc))


if __name__ == "__main__":
    build()
