"""Held without NetLogo or Logos: the recorded numbers of tools/landscape/equations_nls_check.py.

    python -m unittest discover -s tools/landscape -p "test_equations_nls.py" -v

The check itself (it needs NetLogo 7.0.4 and Logos's native engine) writes one file of numbers
per engine; here every number of the NetLogo file must be the same double in the Logos file, every
`update-<result>` procedure of update-procedures.nls must have its numbers in them, and the
library file must hold the three reporters the procedures call.
"""
import pathlib
import re
import sys
import unittest

here = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(here))
import equations_nls_check as check  # noqa: E402

root = here.parents[1]
out = root / "corpus" / "landscape" / "equations"


class RecordedNumbers(unittest.TestCase):
    def test_netlogo_and_logos_gave_the_same_doubles(self):
        a = (out / "equations-nls-netlogo.txt").read_text(encoding="utf-8")
        b = (out / "equations-nls-logos.txt").read_text(encoding="utf-8")
        lines, different = check.compare(a, b)
        self.assertGreater(lines, 20)
        self.assertEqual(different, [])

    def test_every_update_procedure_has_numbers(self):
        procedures = re.findall(r"^to (update-[a-z-]+)", (out / "update-procedures.nls").read_text(encoding="utf-8"), re.M)
        self.assertEqual(len(procedures), 7)  # the eighth equation, the wind step, has its own check
        recorded = (out / "equations-nls-netlogo.txt").read_text(encoding="utf-8")
        for name in procedures:
            self.assertIn("\n" + name, "\n" + recorded, name)

    def test_the_wind_step_check_is_recorded(self):
        text = (root / "corpus" / "landscape" / "wind" / "wind-nls-recorded.csv").read_text(encoding="utf-8")
        self.assertIn("what,number,loss,deposit,dust", text)

    def test_the_library_has_the_three_new_reporters(self):
        code = (root / "landscape" / "nls" / "equations.nls").read_text(encoding="utf-8")
        for name in ("ls-wetness-index", "ls-hillslope-diffusion", "ls-walking-time"):
            self.assertRegex(code, r"(?m)^to-report " + name + r" \[")

    def test_the_check_model_includes_the_library_files(self):
        model = (out / "equations-nls-check.nlogox").read_text(encoding="utf-8")
        for name in ("terrain.nls", "equations.nls", "update-procedures.nls"):
            self.assertIn(name, model)


if __name__ == "__main__":
    unittest.main()
