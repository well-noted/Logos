"""The behavior library's paradigm players in the game (src/behavior.toml, src/behavior.nls).
Runs the model headless in NetLogo 7.0.4; skips without it.
"""
import os
import pathlib
import sys
import unittest

here = pathlib.Path(__file__).resolve().parent
root = here.parent
sys.path.insert(0, str(root / "tools"))

import batch  # noqa: E402
import nlrun  # noqa: E402

MODEL = str(root / "irrigation-game.nlogox")
HAVE = os.path.exists(nlrun.java) and os.path.isdir(nlrun.base)
PARADIGMS = ["random-utility", "satisficing", "prospect-theory", "q-learning", "cultural-imitation", "consumat",
             "bounded-confidence", "planned-behavior"]


@unittest.skipUnless(HAVE, "NetLogo 7.0.4 is not installed here")
class Paradigms(unittest.TestCase):
    def test_every_paradigm_plays_a_whole_game(self):
        for p in PARADIGMS:
            r = batch.run_batch(MODEL, {"scenario": "paradigm", "farmers-paradigm": p}, games=5)
            self.assertEqual(len(r["mean-infra"]), 10, p)
            self.assertTrue(all(0 <= v <= 100 for v in r["mean-infra"]), p)
            for row in r["mean-inv"]:
                self.assertTrue(all(0 <= v <= 10 for v in row), p)
            self.assertTrue(all(v >= 0 for v in r["mean-total-earn"]), p)
            # earnings per round are at most 10 kept plus 20 from water
            self.assertTrue(all(v <= 300 for v in r["mean-total-earn"]), p)

    def test_a_paradigm_game_is_reproducible_from_its_seed(self):
        a = batch.run_batch(MODEL, {"scenario": "paradigm", "farmers-paradigm": "q-learning", "seed": 3}, games=5)
        b = batch.run_batch(MODEL, {"scenario": "paradigm", "farmers-paradigm": "q-learning", "seed": 3}, games=5)
        c = batch.run_batch(MODEL, {"scenario": "paradigm", "farmers-paradigm": "q-learning", "seed": 4}, games=5)
        self.assertEqual(a, b)
        self.assertNotEqual(a, c)

    def test_paradigm_players_mix_with_the_papers_types(self):
        r = batch.run_batch(MODEL, {"scenario": "custom", "player-types": "selfish paradigm cooperative paradigm random",
                                    "farmers-paradigm": "satisficing"}, games=5)
        self.assertEqual(len(r["mean-total-earn"]), 5)

    def test_the_paradigm_players_see_the_whole_canal_or_their_neighbors(self):
        # satisficing needs no peers; cultural imitation copies a peer, so it depends on who is seen
        full = batch.run_batch(MODEL, {"scenario": "paradigm", "farmers-paradigm": "cultural-imitation", "treatment": "full"}, games=30)
        ltd = batch.run_batch(MODEL, {"scenario": "paradigm", "farmers-paradigm": "cultural-imitation", "treatment": "limited"}, games=30)
        self.assertNotEqual(full["mean-inv"], ltd["mean-inv"])

    def test_a_paradigm_player_sees_the_records_of_the_players_that_are_not_paradigm(self):
        # peers' payoffs for both decisions are what imitation and comparison read: the other types write them
        m = ["sum [last-payoff] of farmers with [ptype = \"selfish\"]", "sum [target-last-payoff] of farmers with [ptype = \"selfish\"]",
             "sum [earned] of farmers with [ptype = \"selfish\"]"]
        r = batch.run_batch(MODEL, {"scenario": "custom", "player-types": "paradigm selfish selfish selfish selfish",
                                    "farmers-paradigm": "cultural-imitation"}, games=1, metrics=m)
        last, tlast, earned = (r[k] for k in m)
        self.assertGreater(earned, 0)
        self.assertEqual(last, earned)
        self.assertEqual(tlast, earned)


if __name__ == "__main__":
    unittest.main()
