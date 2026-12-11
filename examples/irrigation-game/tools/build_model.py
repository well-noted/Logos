"""Build irrigation-game.nlogox from src/: code.nls, info-body.md, the behavior library, the bridge files and
the widget list below. Run from anywhere: python tools/build_model.py
"""
import pathlib
from xml.sax.saxutils import escape, quoteattr

here = pathlib.Path(__file__).resolve().parents[1]
src = here / "src"


def read(name):
    return (src / name).read_text(encoding="utf-8").replace("\r\n", "\n")


def info_text():
    return read("info-body.md")


def button(x, y, w, h, display, code, forever=False, until_ticks=False):
    return (
        f'    <button x="{x}" y="{y}" height="{h}" disableUntilTicks="{str(until_ticks).lower()}" '
        f'forever="{str(forever).lower()}" kind="Observer" width="{w}" display={quoteattr(display)}>'
        f"{escape(code)}</button>"
    )


def slider(x, y, var, lo, hi, default, step, w=200, units=None):
    u = f" units={quoteattr(units)}" if units else ""
    return (
        f'    <slider x="{x}" step="{step}" y="{y}" max="{hi}" width="{w}" display={quoteattr(var)} height="50" '
        f'min="{lo}" direction="Horizontal" default="{float(default)}" variable={quoteattr(var)}{u}></slider>'
    )


def chooser(x, y, var, choices, current=0, w=200):
    cs = "\n".join(f'      <choice type="string" value={quoteattr(c)}></choice>' for c in choices)
    return (
        f'    <chooser x="{x}" y="{y}" height="60" variable={quoteattr(var)} current="{current}" width="{w}" '
        f"display={quoteattr(var)}>\n{cs}\n    </chooser>"
    )


def switch(x, y, var, on, w=150):
    return (
        f'    <switch x="{x}" y="{y}" height="40" on="{str(on).lower()}" variable={quoteattr(var)} width="{w}" '
        f"display={quoteattr(var)}></switch>"
    )


def inputbox(x, y, var, value, w=200, h=60):
    return (
        f'    <input x="{x}" y="{y}" height="{h}" variable={quoteattr(var)} multiline="false" width="{w}" '
        f'type="string">{escape(value)}</input>'
    )


def monitor(x, y, w, display, code, precision=0):
    return (
        f'    <monitor x="{x}" precision="{precision}" y="{y}" height="60" fontSize="11" width="{w}" '
        f"display={quoteattr(display)}>{escape(code)}</monitor>"
    )


widgets = [
    '    <view x="10" wrappingAllowedX="false" y="10" frameRate="30.0" minPycor="0" height="250" '
    'showTickCounter="true" patchSize="10.0" fontSize="10" wrappingAllowedY="false" width="670" '
    'maxPycor="24" updateMode="1" maxPxcor="66" minPxcor="0" tickCounterLabel="round"></view>',
    button(10, 270, 90, 40, "setup", "setup"),
    button(105, 270, 90, 40, "go", "go", forever=True, until_ticks=True),
    button(200, 270, 110, 40, "play game", "play-game"),
    button(315, 270, 110, 40, "run batch", "run-batch"),
    switch(430, 275, "show-view?", True),
    chooser(10, 320, "scenario", ["selfish", "cooperative", "random", "mixed", "cc", "sv", "paradigm", "model", "custom", "scripted"], 0),
    chooser(215, 320, "treatment", ["full", "limited"], 0),
    chooser(420, 320, "mix-shares", ["both treatments", "full communication", "limited communication"], 0),
    chooser(10, 385, "calibration", ["appendix, corrected (2017 archive)", "paper, Tables 2 and 3", "custom values"], 0),
    chooser(215, 385, "coop-rounding", ["up", "nearest", "down"], 0),
    slider(420, 385, "seed", 0, 100000, 42, 1),
    slider(10, 450, "num-rounds", 1, 100, 10, 1),
    slider(215, 450, "batch-games", 1, 5000, 100, 1),
    inputbox(420, 450, "player-types", "selfish selfish cooperative random random"),
    inputbox(10, 515, "scripted-investments", "[[5 5 5 5 5] [5 5 5 5 5] [5 5 5 5 5] [5 5 5 5 5] [5 5 5 5 5] [5 5 5 5 5] [5 5 5 5 5] [5 5 5 5 5] [5 5 5 5 5] [5 5 5 5 5]]", w=300, h=60),
    inputbox(315, 515, "scripted-targets", "[[500 500 500 500 500] [500 500 500 500 500] [500 500 500 500 500] [500 500 500 500 500] [500 500 500 500 500] [500 500 500 500 500] [500 500 500 500 500] [500 500 500 500 500] [500 500 500 500 500] [500 500 500 500 500]]", w=300, h=60),
    slider(10, 580, "ec-start", 0, 1, 0.19, 0.01),
    slider(215, 580, "sigma-tremble", 0, 1, 0.39, 0.01),
    slider(420, 580, "gamma-w", 0, 10, 7.1, 0.1),
    slider(10, 635, "lambda-comm", 0, 1, 0.71, 0.01),
    slider(215, 635, "com-limited", 0, 1, 0.17, 0.01),
    slider(420, 635, "lambda-ext", 0, 1, 0.55, 0.01),
    slider(10, 690, "lambda-inv", 0, 1, 0.96, 0.01),
    slider(215, 690, "alpha", -1, 1, 0.98, 0.01),
    slider(420, 690, "beta-sv", -1, 1, 0.79, 0.01),
    slider(10, 745, "tau", 0, 50, 0.72, 0.01),
    slider(215, 745, "umin", 0, 30, 15.5, 0.1),
    slider(420, 745, "frac-satisfied", 0, 1, 0.21, 0.01),
    monitor(700, 10, 90, "round", "round-no"),
    monitor(795, 10, 90, "canal condition", "infra"),
    monitor(890, 10, 90, "water per second", "supply-now"),
    monitor(700, 75, 90, "A tokens", "ifelse-value (count farmers > 0) [ item 0 total-earned-by-position ] [ 0 ]"),
    monitor(795, 75, 90, "B tokens", "ifelse-value (count farmers > 1) [ item 1 total-earned-by-position ] [ 0 ]"),
    monitor(890, 75, 90, "C tokens", "ifelse-value (count farmers > 2) [ item 2 total-earned-by-position ] [ 0 ]"),
    monitor(700, 140, 90, "D tokens", "ifelse-value (count farmers > 3) [ item 3 total-earned-by-position ] [ 0 ]"),
    monitor(795, 140, 90, "E tokens", "ifelse-value (count farmers > 4) [ item 4 total-earned-by-position ] [ 0 ]"),
    (
        '    <plot x="700" autoPlotX="true" yMax="100.0" autoPlotY="false" yAxis="condition" y="205" xMin="0.0" '
        'height="200" legend="false" xMax="10.0" yMin="0.0" width="280" xAxis="round" display="canal condition">\n'
        "      <setup></setup>\n      <update></update>\n"
        '      <pen interval="1.0" mode="0" display="condition" color="-13345367" legend="false">\n'
        "        <setup></setup>\n        <update>plot infra</update>\n      </pen>\n    </plot>"
    ),
]

widgets.append(read("behavior-widgets.xml").rstrip(chr(10)))

person = (
    '    <shape name="person" rotatable="false" editableColorIndex="0">\n'
    '      <polygon color="-1920102913" filled="true" marked="true">\n'
    '        <point x="150" y="15"></point><point x="105" y="60"></point><point x="150" y="105"></point><point x="195" y="60"></point>\n'
    "      </polygon>\n"
    '      <polygon color="-1920102913" filled="true" marked="true">\n'
    '        <point x="105" y="120"></point><point x="195" y="120"></point><point x="225" y="285"></point><point x="75" y="285"></point>\n'
    "      </polygon>\n"
    "    </shape>\n"
)


def experiment(name, setup, constants, metrics, rounds=None):
    ms = "\n".join(f"        <metric>{escape(m)}</metric>" for m in metrics)
    cs = "\n".join(
        f'        <enumeratedValueSet variable="{k}"><value value={quoteattr(v)}></value></enumeratedValueSet>'
        for k, v in constants
    )
    return (
        f'    <experiment name="{name}" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false">\n'
        f"      <setup>{escape(setup)}</setup>\n      <go>run-batch</go>\n"
        "      <exitCondition>b-games &gt; 0</exitCondition>\n"
        f"      <metrics>\n{ms}\n      </metrics>\n      <constants>\n{cs}\n      </constants>\n    </experiment>"
    )


def quote_str(s):
    return '"' + s + '"'


BATCH_METRICS = ["mean-infra", "mean-inv", "mean-water", "mean-tokens", "mean-gini-inv", "mean-gini-tok", "mean-total-earn"]
experiments = [
    experiment(
        f"batch-{sc}-{tr}",
        "setup",
        [("scenario", quote_str(sc)), ("treatment", quote_str(tr)), ("batch-games", "1000"), ("show-view?", "false")]
        # the mixed model's shares are the paper's Table 4 row for the treatment (the rows compare/results.md compares)
        + ([("mix-shares", quote_str({"full": "full communication", "limited": "limited communication"}[tr]))] if sc == "mixed" else []),
        BATCH_METRICS,
    )
    for sc in ("selfish", "cooperative", "random", "mixed", "cc", "sv")
    for tr in ("full", "limited")
]

PARADIGMS = ["random-utility", "satisficing", "prospect-theory", "q-learning", "cultural-imitation", "consumat",
             "bounded-confidence", "planned-behavior"]
TOURNAMENT_METRICS = ["mean [ total-earned ] of farmers", "gini [ total-earned ] of farmers", "mean h-infra", "mean h-gini-inv",
                      "mean h-gini-tok", "item 0 total-earned-by-position", "item 4 total-earned-by-position"]


def tournament(name, treatment, reps):
    """A tournament: five players of one paradigm, each paradigm in turn, both on the same seeds."""
    ms = "\n".join(f"        <metric>{escape(m)}</metric>" for m in TOURNAMENT_METRICS)
    vals = "".join(f'<value value="&quot;{p}&quot;"></value>' for p in PARADIGMS)
    return (
        f'    <experiment name="{name}" repetitions="{reps}" sequentialRunOrder="true" runMetricsEveryStep="false">\n'
        # run r of a paradigm takes seed r - 1 (runs are numbered paradigm by paradigm), so every paradigm plays the same seeds
        f"      <setup>set seed ((behaviorspace-run-number - 1) mod {reps}) setup</setup>\n      <go>play-game</go>\n      <exitCondition>game-over?</exitCondition>\n"
        f"      <metrics>\n{ms}\n      </metrics>\n      <constants>\n"
        '        <enumeratedValueSet variable="scenario"><value value="&quot;paradigm&quot;"></value></enumeratedValueSet>\n'
        f'        <enumeratedValueSet variable="treatment"><value value="&quot;{treatment}&quot;"></value></enumeratedValueSet>\n'
        '        <enumeratedValueSet variable="show-view?"><value value="false"></value></enumeratedValueSet>\n'
        "      </constants>\n      <subExperiments>\n        <subExperiment>\n"
        f'          <enumeratedValueSet variable="farmers-paradigm">{vals}</enumeratedValueSet>\n'
        "        </subExperiment>\n      </subExperiments>\n    </experiment>"
    )


experiments += [tournament("tournament-full", "full", 50), tournament("tournament-limited", "limited", 50)]

doc = (
    '<?xml version="1.0" encoding="utf-8"?>\n<model version="NetLogo 7.0.4" snapToGrid="true">\n'
    "  <code><![CDATA[" + read("code.nls") + "]]></code>\n  <widgets>\n" + "\n".join(widgets) + "\n  </widgets>\n"
    "  <info><![CDATA[" + info_text() + "]]></info>\n  <turtleShapes>\n" + person +
    '    <shape name="default" rotatable="true" editableColorIndex="0">\n'
    '      <polygon color="-1920102913" filled="true" marked="true">\n'
    '        <point x="150" y="5"></point><point x="40" y="250"></point><point x="150" y="205"></point><point x="260" y="250"></point>\n'
    "      </polygon>\n    </shape>\n  </turtleShapes>\n  <linkShapes>\n"
    '    <shape name="default" curviness="0.0">\n      <lines>\n        <line x="0.0" visible="true">\n'
    '          <dash value="1.0"></dash>\n          <dash value="0.0"></dash>\n        </line>\n      </lines>\n'
    "      <indicator>\n"
    '        <shape name="link direction" rotatable="true" editableColorIndex="0">\n'
    '          <line endX="90" startY="150" marked="true" color="-1920102913" endY="180" startX="150"></line>\n'
    "        </shape>\n      </indicator>\n    </shape>\n  </linkShapes>\n"
    "  <experiments>\n" + "\n".join(experiments) + "\n  </experiments>\n</model>\n"
)
import shutil  # noqa: E402

for name in ("behavior.nls", "logos-llm.nls", "logos_llm.py", "logos-llm.toml"):
    shutil.copyfile(src / name, here / name)  # the library, beside the model (NetLogo's include path)
(here / "irrigation-game.nlogox").write_text(doc, encoding="utf-8", newline="\n")
print("wrote", here / "irrigation-game.nlogox", len(doc))
