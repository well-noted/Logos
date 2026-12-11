"""Checks the Learn ABM models of units 2 to 6 in NetLogo 7.0.4 (headless): every model opens and runs, and the
finished models do what each unit's assignment asks for.

    python test_models.py          (needs NetLogo 7.0.4 and Java; NETLOGO_HOME and JAVA_HOME if they are not in the usual place)

The same files are opened through Logos's bridge by crates/logos-bridge-client/tests/learn_abm_models.rs.
Seeds are fixed (1 to N), so a failure is repeatable.
"""
import os
import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import nlmodel  # noqa: E402

UNITS = pathlib.Path(__file__).resolve().parents[1]
MODELS = {
    2: ("neighbors", "neighbors-starter"),
    3: ("footpaths", "footpaths-starter"),
    4: (None, "give-and-take-starter"),
    5: ("shifting-fields", "shifting-fields-starter"),
    6: ("rewire-and-spread", "rewire-and-spread-starter"),
}


def xml(unit, name):
    return (UNITS / f"unit-{unit}" / f"{name}.nlogox").read_text(encoding="utf-8")


def values(rows, name):
    return [float(r[name]) for r in rows]


class Opens(unittest.TestCase):
    def test_every_model_opens_and_runs(self):
        for unit, names in MODELS.items():
            for name in names:
                if name is None:
                    continue
                with self.subTest(unit=unit, model=name):
                    # a model that stops itself (the town has settled, the epidemic is over) ends before tick 15
                    rows = nlmodel.run_many(xml(unit, name), "setup", "go", ["ticks"], 2, ticks=15)
                    self.assertEqual(len(rows), 2)
                    self.assertTrue(all(float(r["ticks"]) >= 1 for r in rows), rows)

    def test_models_carry_no_program_branding_and_have_an_info_tab(self):
        for unit, names in MODELS.items():
            for name in names:
                if name is None:
                    continue
                text = xml(unit, name)
                self.assertNotIn("logos", text.lower(), name)
                self.assertIn("## How to cite", text, name)
                self.assertIn("Copyright 2026 Thomas Tuoti.", text, name)
                self.assertIn("GNU General Public License", text, name)


class Unit2(unittest.TestCase):
    # a reporter that checks the assignment: every unhappy household that moves lands where it is happy
    CHECK = """
to-report moved-and-unhappy-count
  let bad 0
  ask turtles with [ not happy? ] [
    let before patch-here
    relocate
    if patch-here != before [
      let c color
      let total count turtles-on neighbors
      let same count (turtles-on neighbors) with [ color = c ]
      if same < similar-wanted * total / 100 [ set bad bad + 1 ]
    ]
  ]
  report bad
end
to-report moved-count
  let n 0
  ask turtles with [ not happy? ] [
    let before patch-here
    relocate
    if patch-here != before [ set n n + 1 ]
  ]
  report n
end
"""

    def test_no_household_that_moved_is_unhappy_where_it_landed(self):
        # one unhappy household at a time, so nobody else has moved in between: seeds 1 to 5
        model = nlmodel.with_code(xml(2, "neighbors"), self.CHECK.replace("ask turtles with [ not happy? ] [", "ask n-of 40 turtles with [ not happy? ] ["))
        rows = nlmodel.run_many(model, "setup", "tick", ["moved-and-unhappy-count"], 5, ticks=1, constants={"similar-wanted": 50, "density": 80})
        self.assertEqual(values(rows, "moved-and-unhappy-count"), [0.0] * 5)

    def test_the_starter_moves_households_into_unhappiness_and_the_finished_one_does_not(self):
        check = self.CHECK.replace("ask turtles with [ not happy? ] [", "ask n-of 40 turtles with [ not happy? ] [")
        rows = nlmodel.run_many(nlmodel.with_code(xml(2, "neighbors-starter"), check), "setup", "tick", ["moved-and-unhappy-count"], 5, ticks=1, constants={"similar-wanted": 50, "density": 80})
        self.assertGreater(sum(values(rows, "moved-and-unhappy-count")), 0)

    def test_the_walkthrough_numbers(self):
        # percent-similar 73 (70 to 76) at wanted 30 in the starter; the town settles at 75 and not at 76
        rows = nlmodel.run_many(xml(2, "neighbors-starter"), "setup", "go", ["percent-similar", "percent-unhappy"], 5, ticks=250, constants={"density": 80, "similar-wanted": 30})
        for p in values(rows, "percent-similar"):
            self.assertTrue(70 <= p <= 76, p)
        rows = nlmodel.run_many(xml(2, "neighbors-starter"), "setup", "go", ["percent-unhappy"], 3, ticks=120, constants={"density": 80, "similar-wanted": 80})
        for p in values(rows, "percent-unhappy"):
            self.assertGreater(p, 80)


class Unit3(unittest.TestCase):
    def test_houses_match_the_slider_and_nobody_walks_on_water(self):
        for n in (3, 6, 10):
            rows = nlmodel.run_many(xml(3, "footpaths"), "setup", "go", ["count houses", "count walkers with [ [ water? ] of patch-here ]"], 4, ticks=150, constants={"number-of-houses": n, "pond?": "true"}, every_step=True)
            self.assertEqual({r["count houses"] for r in rows}, {str(n)})
            self.assertEqual({r["count walkers with [ [ water? ] of patch-here ]"] for r in rows}, {"0"})

    def test_the_starter_has_six_houses_and_the_paths_form(self):
        rows = nlmodel.run_many(xml(3, "footpaths-starter"), "setup", "go", ["count houses", "count patches with [ wear > 3 ]"], 3, ticks=400)
        self.assertEqual({r["count houses"] for r in rows}, {"6"})
        for p in values(rows, "count patches with [ wear > 3 ]"):
            self.assertGreater(p, 100)

    def test_pull_zero_gives_more_worn_ground_and_high_fade_with_few_walkers_gives_none(self):
        m = xml(3, "footpaths-starter")
        zero = values(nlmodel.run_many(m, "setup", "go", ["count patches with [ wear > 3 ]"], 3, ticks=400, constants={"pull": 0}), "count patches with [ wear > 3 ]")
        two = values(nlmodel.run_many(m, "setup", "go", ["count patches with [ wear > 3 ]"], 3, ticks=400, constants={"pull": 2}), "count patches with [ wear > 3 ]")
        self.assertGreater(min(zero), max(two))
        gone = values(nlmodel.run_many(m, "setup", "go", ["count patches with [ wear > 3 ]"], 3, ticks=400, constants={"fade": 10, "number-of-walkers": 10}), "count patches with [ wear > 3 ]")
        self.assertEqual(gone, [0.0] * 3)


class Unit4(unittest.TestCase):
    def test_the_run_to_run_spread_the_unit_quotes(self):
        rows = nlmodel.run_many(xml(4, "give-and-take-starter"), "setup", "go", ["percent-helpers"], 10, ticks=300, constants={"cost": 1, "benefit": 4})
        v = values(rows, "percent-helpers")
        self.assertGreater(max(v) - min(v), 8)          # runs of one setting differ by many points
        self.assertTrue(10 < sum(v) / len(v) < 35)


class Unit5(unittest.TestCase):
    def test_variation_off_gives_one_color_and_identical_offspring_on_gives_several(self):
        m = xml(5, "shifting-fields")
        base = ["length remove-duplicates [ color ] of households", "length remove-duplicates [ fields ] of households", "length remove-duplicates [ move-below ] of households"]
        off = nlmodel.run_many(m, "setup", "go", base + ["count households"], 4, ticks=60, constants={"variation?": "false"})
        for r in off:
            self.assertEqual(r[base[0]], "1", "off: one color")
            self.assertEqual(r[base[1]], "1", "off: offspring are copies")
            self.assertEqual(r[base[2]], "1", "off: offspring are copies")
        on = nlmodel.run_many(m, "setup", "go", base + ["count households"], 4, ticks=60, constants={"variation?": "true", "variation-chance": 50})
        self.assertTrue(any(int(r[base[0]]) > 1 for r in on), "on: several colors")
        self.assertTrue(any(int(r[base[1]]) > 1 for r in on), "on: fields vary")

    def test_the_starter_runs_for_500_ticks_without_error(self):
        rows = nlmodel.run_many(xml(5, "shifting-fields-starter"), "setup", "go", ["count households"], 2, ticks=500)
        self.assertEqual(len(rows), 2)


class Unit6(unittest.TestCase):
    NAMES = ["count links", "rewired", "average-path-length", "average-clustering"]

    def run_setup(self, network, percent, name="rewire-and-spread"):
        return nlmodel.run_many(xml(6, name), "setup", "tick", self.NAMES, 3, ticks=1, constants={"network-type": f'"{network}"', "rewire-percent": percent})

    def test_the_rewired_count_matches_the_slider_and_the_links_do_not_change(self):
        for percent in (0, 10, 25, 50, 100):
            for r in self.run_setup("small world", percent):
                self.assertEqual(r["count links"], "200")
                self.assertEqual(float(r["rewired"]), round(percent / 100 * 200), percent)

    def test_the_chooser_switches_networks(self):
        ring = self.run_setup("ring", 50)
        rnd = self.run_setup("random", 50)
        self.assertEqual({r["rewired"] for r in ring}, {"0"})
        self.assertEqual({r["rewired"] for r in rnd}, {"200"})
        self.assertGreater(min(values(ring, "average-path-length")), 10)
        self.assertTrue(all(p < 6 for p in values(rnd, "average-path-length") if p > 0))

    def test_two_reporters_return_numbers(self):
        for r in self.run_setup("small world", 10):
            self.assertGreater(float(r["average-path-length"]), 0)
            self.assertGreater(float(r["average-clustering"]), 0)

    def test_the_starter_has_a_ring_and_zero_stubs(self):
        for r in self.run_setup("small world", 10, "rewire-and-spread-starter"):
            self.assertEqual((r["count links"], r["rewired"], r["average-path-length"], r["average-clustering"]), ("200", "0", "0", "0"))


class RunLength(unittest.TestCase):
    """A run has a length: a model that cannot settle stops at its limit, and go on a settled town looks again."""

    def test_models_stop_at_their_limit(self):
        for unit, name, setup, limit in ((2, "neighbors-starter", "setup", 500), (3, "footpaths-starter", "setup", 400), (4, "give-and-take-starter", "setup", 300), (5, "shifting-fields-starter", "setup", 500)):
            extra = {"similar-wanted": 80} if unit == 2 else {}
            rows = nlmodel.run_many(xml(unit, name), setup, "go", ["ticks"], 2, ticks=limit + 100, constants=extra)
            self.assertEqual(set(values(rows, "ticks")), {float(limit)}, name)

    def test_go_on_a_settled_town_looks_again_after_the_slider_moves(self):
        m = xml(2, "neighbors-starter")
        settled = nlmodel.run_many(m, "setup", "go", ["ticks", "percent-unhappy"], 5, ticks=100, constants={"similar-wanted": 30, "density": 80})
        again = nlmodel.run_many(m, "setup repeat 100 [ go ] set similar-wanted 70 repeat 5 [ go ]", "tick", ["ticks", "percent-unhappy"], 5, ticks=1, constants={"similar-wanted": 30, "density": 80})
        for a, b in zip(sorted(settled, key=lambda r: int(r["run-seed"])), sorted(again, key=lambda r: int(r["run-seed"]))):
            self.assertGreater(float(b["ticks"]), float(a["ticks"]) + 1, "go ran again after the slider moved")


if __name__ == "__main__":
    if not os.path.isfile(nlmodel.jar()):
        sys.exit("NetLogo 7.0.4 not found")
    unittest.main(verbosity=2)
