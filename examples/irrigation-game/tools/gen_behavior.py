"""Makes src/behavior.toml and src/behavior.nls (the behavior library for the five farmers) with the
library's own generator, headless, through `logos mcp` (tools/mcp_call.py), in a scratch folder.

    python tools/gen_behavior.py [LOGOS.exe]

Settings: two decisions per farmer, the investment (options i0 to i10, scored by `invest-utility`)
and the water target (options t0 to t500, scored by `target-utility`); the payoff is the round's
earnings. The two reporters and `satisfaction-now` are in src/code.nls. After this, run
tools/build_model.py, which copies the library beside the model and wires its widgets.
The widgets and the farmers-own list in src/ (behavior-widgets.xml, behavior-own.txt) are what the
generator wires into the model; regenerate them only if the settings below change.
"""
import json
import os
import shutil
import subprocess
import sys
import tempfile

here = os.path.dirname(os.path.abspath(__file__))
src = os.path.join(here, "..", "src")
OPTIONS = [{"name": f"i{x}", "utility": f"invest-utility {x}"} for x in range(11)]
TARGETS = [{"name": f"t{t}", "utility": f"target-utility {t}"} for t in (0, 150, 200, 250, 300, 350, 400, 500)]
CONFIG = {
    "breed": "farmers", "model": None, "add_widgets": True,
    "config": {
        "paradigm": "random-utility", "topology": "moore-radius", "payoff_reporter": "earned",
        "satisfaction_reporter": "satisfaction-now",
        "enabled_paradigms": ["random-utility", "satisficing", "prospect-theory", "q-learning", "cultural-imitation",
                              "consumat", "bounded-confidence", "planned-behavior"],
        "options": OPTIONS,
        "decisions": [{"name": "target", "options": TARGETS, "payoff_reporter": "earned"}],
    },
}

tmp = tempfile.mkdtemp(prefix="behavior_")
shutil.copyfile(os.path.join(here, "..", "irrigation-game.nlogox"), os.path.join(tmp, "irrigation-game.nlogox"))
cfg = os.path.join(tmp, "apply.json")
json.dump(CONFIG, open(cfg, "w", encoding="utf-8"))
cmd = [sys.executable, os.path.join(here, "mcp_call.py"), tmp, "behavior_apply", cfg] + sys.argv[1:2]
r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8")
if "isError\": true" in r.stdout:
    raise SystemExit(r.stdout[-1500:])
for name in ("behavior.toml", "behavior.nls"):
    shutil.copyfile(os.path.join(tmp, name), os.path.join(src, name))
print("wrote src/behavior.toml and src/behavior.nls from", tmp)
