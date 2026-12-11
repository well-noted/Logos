"""The model hook: `model` players ask a decision API (here a stand-in on 127.0.0.1) for a
probability over each option and draw the choice with the model's own random numbers. No provider
is called. Runs NetLogo 7.0.4 headless with its py extension.

The tests skip, saying why, only where the machine cannot run them: no NetLogo, or no Python 3 or no
py extension for the hook. A model that fails to compile, or a bridge that fails to start, FAILS.
"""
import json
import os
import pathlib
import re
import shutil
import sys
import tempfile
import unittest

here = pathlib.Path(__file__).resolve().parent
root = here.parent
sys.path.insert(0, str(root / "tools"))

import batch  # noqa: E402
import nlrun  # noqa: E402
import stand_in_decider  # noqa: E402

HAVE = os.path.exists(nlrun.java) and os.path.isdir(nlrun.base)
FILES = ["irrigation-game.nlogox", "behavior.nls", "logos-llm.nls", "logos_llm.py", "logos-llm.toml"]


def python_for_the_hook():
    """Why the hook cannot run here, or None: it needs Python 3 on the PATH and NetLogo's py extension."""
    if not HAVE:
        return "NetLogo 7.0.4 is not installed here"
    if not (shutil.which("python3") or shutil.which("python")):
        return "there is no Python 3 on the PATH for NetLogo's py extension"
    layouts = [os.path.join(nlrun.base, *p, "py", "py.jar") for p in (("extensions", ".bundled"), ("extensions",))]
    if not any(os.path.exists(p) for p in layouts):
        return "NetLogo here has no py extension"
    return None


WHY_NOT = python_for_the_hook()


def model_folder(port):
    """A copy of the model with the hook's settings pointed at the stand-in."""
    d = tempfile.mkdtemp(prefix="hook_")
    for f in FILES:
        shutil.copyfile(root / f, os.path.join(d, f))
    toml = re.sub(r'(?m)^provider = "jev"$', f'provider = "jev"\naddress = "http://127.0.0.1:{port}"',
                  (root / "logos-llm.toml").read_text(encoding="utf-8"))
    pathlib.Path(d, "logos-llm.toml").write_text(toml, encoding="utf-8")
    return os.path.join(d, "irrigation-game.nlogox")


def environment_without_python():
    """The environment with every PATH directory that holds a Python removed, and PYTHON* variables."""
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith("PYTHON")}
    keep = [d for d in env.get("PATH", "").split(os.pathsep)
            if not any(os.path.exists(os.path.join(d, n)) for n in ("python.exe", "python3.exe", "py.exe", "python", "python3"))]
    env["PATH"] = os.pathsep.join(keep)
    return env


@unittest.skipUnless(WHY_NOT is None, f"the model hook's tests need more here: {WHY_NOT}")
class ModelHook(unittest.TestCase):
    def setUp(self):
        os.environ["JEV_API_KEY"] = "not-a-real-key"  # the stand-in ignores it
        self.server, self.calls = stand_in_decider.serve()
        self.model = model_folder(self.server.server_address[1])

    def tearDown(self):
        self.server.shutdown()
        self.server.server_close()

    def play(self, seed=1, rounds=3, extra=None):
        p = {"scenario": "model", "num-rounds": rounds, "seed": seed}
        p.update(extra or {})
        return batch.run_batch(self.model, p, games=1, timeout=300)  # a run that fails to end must fail the test, not hang it

    def test_two_calls_per_player_and_round_and_every_option_scored(self):
        self.play(rounds=3)
        self.assertEqual(len(self.calls), 5 * 3 * 2)
        sizes = {len(c["questions"]["decision"]["criteria"]) for c in self.calls}
        self.assertEqual(sizes, {11, 8})  # the investment's 11 options and the water target's 8
        for c in self.calls[:2]:
            self.assertIn("position", c["state"])
            self.assertIn("Round 1 of 3", c["state"])

    def test_no_persona_and_no_forecast_in_the_prompt(self):
        self.play(rounds=2)
        text = " ".join(c["state"] for c in self.calls).lower()
        for word in ("you should", "cooperate", "selfish", "best option", "would earn"):
            self.assertNotIn(word, text)

    def test_a_player_sees_only_what_it_can_see(self):
        # limited treatment: in round 2 the head's prompt names its neighbor B and nobody else
        self.play(rounds=2, extra={"treatment": "limited"})
        round_two_invest = [c["state"] for c in self.calls if "Round 2 of 2" in c["state"] and "position 1 of 5" in c["state"]]
        self.assertTrue(round_two_invest)
        for state in round_two_invest:
            self.assertIn("The farmer at position 2", state)
            for other in (3, 4, 5):
                self.assertNotIn(f"The farmer at position {other}", state)

    def test_the_choice_is_drawn_with_the_models_own_seeded_random_numbers(self):
        a = self.play(seed=7)
        b = self.play(seed=7)
        c = self.play(seed=8)
        self.assertEqual(a, b)
        self.assertNotEqual(a, c)
        # In round 1 the stand-in puts 70 percent on investing 0 and 3 percent on each other amount,
        # so over four seeds and five players the draws are not all 0.
        invested = []
        for seed in (1, 2, 3, 4):
            invested += self.play(seed=seed, rounds=1)["mean-inv"][0]
        self.assertEqual(len(invested), 20)
        self.assertTrue(any(v > 0 for v in invested), "every draw was the stand-in's favorite")
        self.assertTrue(any(v == 0 for v in invested), "no draw was the stand-in's favorite")

    def test_a_model_player_mixes_with_the_papers_types(self):
        r = self.play(extra={"scenario": "custom", "player-types": "model selfish cooperative random model"})
        self.assertEqual(len(r["mean-total-earn"]), 5)
        self.assertEqual(len(self.calls), 2 * 3 * 2)  # two model players, three rounds, two decisions

    def test_a_batch_of_games_asks_for_each_players_decision(self):
        self.play(rounds=2, extra={"scenario": "model", "batch-games": 2})
        self.assertEqual(len(self.calls), 2 * 5 * 2 * 2)  # two games, five players, two rounds, two decisions


@unittest.skipUnless(HAVE, "NetLogo 7.0.4 is not installed here")
class NothingIsCalledWithoutModelPlayers(unittest.TestCase):
    def test_games_without_model_players_run_with_no_python_and_make_no_call(self):
        # Info: "every other scenario opens and runs without Python", and no call is made unless a
        # game has a model player. The hook's address points at a live stand-in; the environment has
        # no Python at all, so the py extension could not start one either.
        server, calls = stand_in_decider.serve()
        try:
            os.environ["JEV_API_KEY"] = "not-a-real-key"
            model = model_folder(server.server_address[1])
            for scenario in ("selfish", "paradigm", "cc"):
                r = batch.run_batch(model, {"scenario": scenario, "num-rounds": 3}, games=2, env=environment_without_python())
                self.assertEqual(len(r["mean-total-earn"]), 5, scenario)
            self.assertEqual(calls, [])
        finally:
            server.shutdown()
            server.server_close()


class Settings(unittest.TestCase):
    def test_the_two_decisions_and_their_options(self):
        text = (root / "logos-llm.toml").read_text(encoding="utf-8")
        self.assertIn("[decisions.invest]", text)
        self.assertIn("[decisions.target]", text)
        self.assertEqual(len(re.findall(r'(?m)^pick = "sample"', text)), 2)  # the draw is the model's own, for both


if __name__ == "__main__":
    unittest.main()
