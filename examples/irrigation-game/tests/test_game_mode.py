"""Tests of the game mode. They run the model headless in NetLogo 7.0.4 and skip, saying so, when
it is not installed (set NETLOGO_HOME and JAVA_HOME for another place).

    python -m unittest discover -s examples/irrigation-game/tests -v
"""
import os
import pathlib
import random
import sys
import unittest

here = pathlib.Path(__file__).resolve().parent
root = here.parent
sys.path.insert(0, str(root / "tools"))
sys.path.insert(0, str(here))

import batch  # noqa: E402
import nlrun  # noqa: E402
import reference  # noqa: E402

MODEL = str(root / "irrigation-game.nlogox")
HAVE_NETLOGO = os.path.exists(nlrun.java) and os.path.isdir(nlrun.base)


def nl_matrix(m):
    return "[" + " ".join("[" + " ".join(str(v) for v in row) + "]" for row in m) + "]"


@unittest.skipUnless(HAVE_NETLOGO, "NetLogo 7.0.4 is not installed here")
class GameRules(unittest.TestCase):
    def one_game(self, inv, tgt):
        res = batch.run_batch(
            MODEL,
            {"scenario": "scripted", "scripted-investments": nl_matrix(inv), "scripted-targets": nl_matrix(tgt)},
            games=1,
        )
        return res

    def compare(self, inv, tgt):
        res = self.one_game(inv, tgt)
        ref = reference.play(inv, tgt)
        for r, row in enumerate(ref):
            self.assertEqual(res["mean-infra"][r], row["infra"], f"infra, round {r + 1}")
            self.assertEqual(res["mean-water"][r], row["water"], f"water, round {r + 1}")
            self.assertEqual(res["mean-tokens"][r], row["tokens"], f"tokens, round {r + 1}")
        earn = [sum(row["earn"][p] for row in ref) for p in range(5)]
        self.assertEqual(res["mean-total-earn"], earn)

    def test_nobody_invests_nobody_waters(self):
        self.compare([[0] * 5] * 10, [[500] * 5] * 10)

    def test_everyone_invests_everything(self):
        self.compare([[10] * 5] * 10, [[300] * 5] * 10)

    def test_the_head_takes_everything(self):
        self.compare([[5] * 5] * 10, [[900, 0, 0, 0, 0]] * 10)

    def test_random_scripts_match_the_reference(self):
        rng = random.Random(20261110)
        targets = [0, 100, 150, 200, 250, 300, 350, 400, 500, 550, 650, 800, 900]
        for _ in range(8):
            inv = [[rng.randint(0, 10) for _ in range(5)] for _ in range(10)]
            tgt = [[rng.choice(targets) for _ in range(5)] for _ in range(10)]
            self.compare(inv, tgt)


@unittest.skipUnless(HAVE_NETLOGO, "NetLogo 7.0.4 is not installed here")
class Players(unittest.TestCase):
    def test_cooperative_players_reach_the_social_optimum(self):
        # The paper: "A social optimum strategy would lead to an average of 196 tokens per person
        # over the 10 rounds."
        res = batch.run_batch(MODEL, {"scenario": "cooperative"}, games=5)
        self.assertEqual(sum(res["mean-total-earn"]) / 5, 196)

    def test_selfish_players_downstream_never_invest(self):
        # The paper's description of the selfish model: positions D and E never invest.
        res = batch.run_batch(MODEL, {"scenario": "selfish"}, games=5)
        for row in res["mean-inv"]:
            self.assertEqual(row[3], 0)
            self.assertEqual(row[4], 0)

    def test_random_players_invest_five_on_average(self):
        res = batch.run_batch(MODEL, {"scenario": "random"}, games=200)
        flat = [v for row in res["mean-inv"] for v in row]
        self.assertAlmostEqual(sum(flat) / len(flat), 5.0, delta=0.15)

    def test_a_game_is_reproducible_from_its_seed(self):
        a = batch.run_batch(MODEL, {"scenario": "random", "seed": 7}, games=10)
        b = batch.run_batch(MODEL, {"scenario": "random", "seed": 7}, games=10)
        c = batch.run_batch(MODEL, {"scenario": "random", "seed": 8}, games=10)
        self.assertEqual(a, b)
        self.assertNotEqual(a, c)


@unittest.skipUnless(HAVE_NETLOGO, "NetLogo 7.0.4 is not installed here")
class View(unittest.TestCase):
    def test_drawing_the_canal_changes_no_result(self):
        # the scene is drawn by commands that draw no random number and set nothing the game reads
        sys.path.insert(0, str(root / "compare"))
        import my_run

        for scenario in ("random", "mixed", "paradigm"):
            on = my_run.my_games(scenario, "full", n_games=2, seed=5, extra={"show-view?": True})
            off = my_run.my_games(scenario, "full", n_games=2, seed=5, extra={"show-view?": False})
            self.assertEqual(on, off, scenario)


class Tables(unittest.TestCase):
    def test_reference_tables_match_the_papers_steps(self):
        self.assertEqual([reference.delivery(v) for v in (0, 45, 46, 51, 52, 55, 56, 58, 59, 61, 62, 65, 66, 70, 71, 80, 81, 100)],
                         [0, 0, 5, 5, 10, 10, 15, 15, 20, 20, 25, 25, 30, 30, 35, 35, 40, 40])
        self.assertEqual(reference.tokens(149), 0)
        self.assertEqual(reference.tokens(150), 1)
        self.assertEqual(reference.tokens(549), 20)
        self.assertEqual(reference.tokens(550), 19)
        self.assertEqual(reference.tokens(899), 1)
        self.assertEqual(reference.tokens(900), 0)


if __name__ == "__main__":
    unittest.main()
