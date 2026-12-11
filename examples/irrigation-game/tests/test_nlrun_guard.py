"""The guard around headless BehaviorSpace runs (tools/nlrun.py, tools/same_numbers.py).

NetLogo 7.0.4 headless hides a runtime error: exit code 0, nothing printed, and a row still written.
The checks on hand-made tables need no NetLogo; the run of a small model whose go fails at tick 2
needs NetLogo 7.0.4 and skips without it.
"""
import os
import pathlib
import subprocess
import sys
import tempfile
import unittest
from types import SimpleNamespace

here = pathlib.Path(__file__).resolve().parent
tools = here.parent / "tools"
sys.path.insert(0, str(tools))

import nlrun  # noqa: E402

HAVE = os.path.exists(nlrun.java) and os.path.isdir(nlrun.base)
OK = SimpleNamespace(returncode=0, stdout="", stderr="")
MODEL = """<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[to setup
  clear-all
  reset-ticks
end

to go
  if ticks = 2 [ error "boom" ]
  tick
end
]]></code>
  <widgets>
    <view x="0" wrappingAllowedX="true" y="0" frameRate="30.0" minPycor="-5" height="110" showTickCounter="true" patchSize="10.0" fontSize="10" wrappingAllowedY="true" width="110" tickCounterLabel="ticks" maxPycor="5" updateMode="1" maxPxcor="5" minPxcor="-5"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
</model>
"""


def table(rows, ticks=None):
    """A BehaviorSpace table of one run: a row per step, ticks (when given) per row."""
    head = '"[run number]","[step]","ticks"' if ticks is not None else '"[run number]","[step]"'
    lines = ['"BehaviorSpace results (NetLogo 7.0.4)"', head]
    for step in range(rows):
        lines.append(f'"1","{step}","{ticks(step)}"' if ticks is not None else f'"1","{step}"')
    return "\n".join(lines) + "\n"


def write(text):
    handle, path = tempfile.mkstemp(suffix=".csv")
    with os.fdopen(handle, "w", encoding="utf-8", newline="") as f:
        f.write(text)
    return path


class Checks(unittest.TestCase):
    def test_a_clean_run_passes(self):
        self.assertIsNone(nlrun.failure(OK, write(table(4, lambda s: s)), steps=3))

    def test_an_error_line_in_the_output_is_refused(self):
        result = SimpleNamespace(returncode=0, stdout="NETLOGO ERROR in go: boom\n", stderr="")
        self.assertIn("boom", nlrun.failure(result, write(table(4, lambda s: s)), steps=3))

    def test_a_nonzero_exit_is_refused(self):
        self.assertIn("exited with 1", nlrun.failure(SimpleNamespace(returncode=1, stdout="", stderr=""), write(table(2, lambda s: s))))

    def test_a_missing_row_is_refused(self):
        self.assertIn("3 rows for 3 steps", nlrun.failure(OK, write(table(3, lambda s: s)), steps=3))

    def test_a_model_that_ends_itself_is_allowed_when_it_says_so(self):
        path = write(table(3, lambda s: s))
        self.assertIsNone(nlrun.failure(OK, path, steps=3, early_stop=True))

    def test_ticks_behind_the_step_is_refused(self):
        self.assertIn("ticks", nlrun.failure(OK, write(table(4, lambda s: min(s, 1))), steps=3))

    def test_a_table_without_ticks_is_refused_unless_ticks_are_not_checked(self):
        path = write(table(4))
        self.assertIn("no", nlrun.failure(OK, path, steps=3))
        self.assertIsNone(nlrun.failure(OK, path, steps=3, check_ticks=False))


class SameNumbers(unittest.TestCase):
    def compare(self, a, b, *extra):
        r = subprocess.run([sys.executable, str(tools / "same_numbers.py"), write(a), write(b), *extra], capture_output=True, text=True)
        return r.returncode, r.stdout

    def test_two_clean_equal_tables_match(self):
        code, out = self.compare(table(4, lambda s: s), table(4, lambda s: s), "--steps", "3")
        self.assertEqual(code, 0, out)

    def test_two_failed_runs_are_not_compared(self):
        short = table(3, lambda s: s)
        code, out = self.compare(short, short, "--steps", "3")
        self.assertEqual(code, 1, out)
        self.assertIn("NOT COMPARED", out)

    def test_one_failed_side_is_a_difference(self):
        code, out = self.compare(table(4, lambda s: s), table(4, lambda s: min(s, 1)), "--steps", "3")
        self.assertEqual(code, 1, out)
        self.assertIn("DIFFERS", out)

    def test_an_error_logged_on_both_sides_is_not_compared(self):
        log = write("NETLOGO ERROR in go: boom\n")
        clean = table(4, lambda s: s)
        code, out = self.compare(clean, clean, "--netlogo-log", log, "--native-log", log)
        self.assertEqual(code, 1, out)
        self.assertIn("NOT COMPARED", out)


@unittest.skipUnless(HAVE, "NetLogo 7.0.4 is not installed here")
class Repro(unittest.TestCase):
    """go fails at tick 2 in a three-step experiment that records every step."""

    def run_model(self, setup, go):
        with tempfile.TemporaryDirectory() as d:
            model = os.path.join(d, "boom.nlogox")
            pathlib.Path(model).write_text(MODEL, encoding="utf-8")
            setup_file = os.path.join(d, "boom.xml")
            pathlib.Path(setup_file).write_text(
                '<?xml version="1.0" encoding="utf-8"?>\n<experiments>\n'
                '  <experiment name="boom" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="true" timeLimit="3">\n'
                f"    <setup>{setup}</setup>\n    <go>{go}</go>\n    <metrics>\n      <metric>ticks</metric>\n    </metrics>\n"
                "  </experiment>\n</experiments>\n", encoding="utf-8")
            result = nlrun.run(model, "boom", os.path.join(d, "boom.csv"), setup_file, timeout=300)
            return result, nlrun.failure(result, os.path.join(d, "boom.csv"), steps=3)

    def test_the_error_in_go_is_refused(self):
        result, why = self.run_model(nlrun.wrap_setup("setup"), nlrun.wrap_go("go"))
        self.assertTrue(why and "boom" in why, (why, result.stdout, result.stderr))

    def test_an_unwrapped_run_still_shows_the_stalled_ticks(self):
        """Without the wrappers NetLogo says nothing, but the ticks metric still gives the run away."""
        result, why = self.run_model("setup", "go")
        self.assertEqual(result.returncode, 0)
        self.assertTrue(why and "ticks" in why, why)


if __name__ == "__main__":
    unittest.main()
