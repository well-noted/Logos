"""The model against the irrigation GABM model, a separate program, run headless through its
documented settings and reporters (compare/gabm_run.py). Selfish and cooperative players must agree
exactly in both treatments; random and mixed players within sampling error. Skips, saying so,
without NetLogo or without the GABM model (set GABM_MODEL to its .nlogox).

The full table, with 1,000 games a row and the conditional cooperation and social values rows,
is compare/results.md, written by `python compare/compare_rules.py`.
"""
import os
import pathlib
import sys
import unittest

here = pathlib.Path(__file__).resolve().parent
root = here.parent
sys.path.insert(0, str(root / "compare"))
sys.path.insert(0, str(root / "tools"))

import nlrun  # noqa: E402

GABM = os.environ.get("GABM_MODEL", "")
HAVE = os.path.exists(nlrun.java) and os.path.isdir(nlrun.base) and bool(GABM) and os.path.exists(GABM)


@unittest.skipUnless(HAVE, "NetLogo 7.0.4 or the irrigation GABM model is not here")
class AgainstTheGabmModel(unittest.TestCase):
    def test_rule_players_agree_exactly(self):
        import compare_rules as c

        for sc in ("selfish", "cooperative"):
            for tr, msg in c.TREAT:
                self.assertEqual(c.exact(sc, sc, tr, msg), 0, f"{sc}, {tr}")

    def test_random_and_mixed_players_agree_statistically(self):
        import compare_rules as c

        cells, worst, over = c.statistical("random", "random", "full", "global", 400)
        # 130 cells, so by chance a few can pass 3; none should pass 5
        self.assertLess(abs(worst[1]), 5, worst)
        self.assertLessEqual(over, 4)
        label, ps, pr = "full communication", 0.07, 0.06
        cells, worst, over = c.statistical(
            "mixed", "mix", "full", "global", 400, {"mix-shares": label}, {"shareselfish": ps, "sharerandom": pr}
        )
        self.assertLess(abs(worst[1]), 5, worst)
        self.assertLessEqual(over, 4)


if __name__ == "__main__":
    unittest.main()
