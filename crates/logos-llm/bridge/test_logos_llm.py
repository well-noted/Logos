"""Tests of logos_llm.py against a fake provider on 127.0.0.1, called the way logos-llm.nls
calls it. Run with
`python -m unittest test_logos_llm` in this folder; standard library only."""

import json
import os
import pathlib
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import logos_llm

KEY = "sk-test-key-0123456789"


class Fake:
    """Answers each provider's path; `replies` gives chat replies in order."""

    def __init__(self):
        self.requests = []
        self.replies = []
        self.short = False  # leave the last option out of Jev's choice answers
        fake = self

        class H(BaseHTTPRequestHandler):
            def log_message(self, *a):
                pass

            def do_POST(self):
                body = json.loads(self.rfile.read(int(self.headers["content-length"])))
                fake.requests.append((self.path, dict(self.headers), body))
                text = fake.replies.pop(0) if fake.replies else "ok"
                if self.path.endswith("/v1/messages"):
                    out = {"type": "message", "content": [{"type": "text", "text": text}], "usage": {}}
                elif self.path.endswith("/chat/completions"):
                    out = {"choices": [{"message": {"content": text}}]}
                elif self.path.endswith("/api/chat"):
                    out = {"message": {"content": text}, "done": True}
                elif self.path.endswith("/embeddings"):
                    out = {"data": [{"embedding": [0.1, 0.25, -0.5]}], "usage": {"prompt_tokens": 2}}
                elif self.path.endswith("/api/embed"):
                    out = {"embeddings": [[1, 0.5]], "prompt_eval_count": 3}
                elif self.path.endswith("/systemone"):
                    q = body["questions"]["decision"]
                    if q["type"] == "choice":
                        names = list(q["criteria"])
                        probs = {n: (0.7 if i == 1 else 0.3 / (len(names) - 1)) for i, n in enumerate(names)}
                        if fake.short:
                            del probs[names[-1]]
                        out = {"model": "jev-1", "answers": {"decision": {"type": "choice", "choice": names[1], "confidence": 0.7, "probabilities": probs}}, "usage": {"input_tokens": 5, "output_tokens": 1}}
                    elif q["type"] == "noul":
                        out = {"model": "jev-1", "answers": {"decision": {"type": "noul", "noul": 0.8}}, "usage": {"input_tokens": 5, "output_tokens": 1}}
                    else:
                        out = {"model": "jev-1", "answers": {"decision": {"type": "score", "score": 1.6, "confidence": 0.6, "legend": {}, "probabilities": {"0": 0.1, "1": 0.2, "2": 0.7}}}, "usage": {"input_tokens": 5, "output_tokens": 1}}
                elif self.path.endswith("/decisions"):
                    q = body["questions"][0]
                    vals = [c["value"] for c in q["choices"]]
                    out = {"model": "gpt-6-luna", "usage": {}, "answers": [{"type": "choice", "name": "decision", "choice": vals[2], "confidence": 0.6,
                           "probabilities": [{"value": v, "probability": (0.6 if i == 2 else 0.2)} for i, v in enumerate(vals)]}]}
                else:
                    self.send_response(404)
                    self.end_headers()
                    return
                data = json.dumps(out).encode()
                self.send_response(200)
                self.send_header("content-type", "application/json")
                self.send_header("content-length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), H)
        self.url = f"http://127.0.0.1:{self.server.server_address[1]}"
        threading.Thread(target=self.server.serve_forever, daemon=True).start()


SETTINGS = """
# written by Logos
format = 1

[provider]
kind = "anthropic"
model = "claude-test"
address = "{url}"
address_input = "ollama-base-url"
max_tokens = 50

[agents.households]
system = "You are a household."
prompt = "You have [food-storage] food and [count turtles-here] neighbors."
memory = 2
response = "choice"
options = ["stay", "move"]
on_failure = "retry"
retries = 1

[agents.farmers]
prompt = "Yield [yield]."
response = "number"
range = [0, 10]
on_failure = "default"
default = 5

[agents.traders]
response = "json"
fields = ["mood", "price"]
on_failure = "stop"

[agents.herders.provider]
kind = "ollama"
model = "gemma4"
embedding_model = "all-minilm"
address = "{url}"

[agents.embedder.provider]
kind = "openai"
model = "gpt-test"
address = "{url}/v1"

[messages]
households = ["households"]

[decisions.migrate]
kind = "choice"
instructions = "Should the household migrate?"
situation = "Food [food-storage]."
options = [{{ name = "stay", description = "Keep farming here" }}, {{ name = "north", description = "Move north" }}, {{ name = "south" }}]
provider = "jev"
address = "{url}"
pick = "sample"

[decisions.migrate-strict]
kind = "choice"
instructions = "Should the household migrate?"
options = ["stay", "north", "south"]
provider = "jev"
address = "{url}"
pick = "sample"
uneven = "error"

[decisions.migrate-openai]
kind = "choice"
instructions = "Should the household migrate?"
situation = "Food [food-storage]."
options = ["stay", "north", "south"]
provider = "openai-decisions"
address = "{url}/v1"

[decisions.raid]
kind = "predicate"
instructions = "Will the household raid?"
provider = "jev"
address = "{url}"

[decisions.raid-chat]
kind = "predicate"
instructions = "Will the household raid?"
provider = "chat"
"""


def ctx(who, kind, step, toks, vals, question=""):
    return [who, kind, step, [toks, vals], question]


class BridgeTest(unittest.TestCase):
    def setUp(self):
        self.fake = Fake()
        os.environ.pop("LOGOS_LLM_PROXY", None)
        os.environ["ANTHROPIC_API_KEY"] = KEY
        os.environ["JEV_API_KEY"] = KEY
        os.environ["OPENAI_API_KEY"] = KEY
        self.text = SETTINGS.format(url=self.fake.url)
        logos_llm.setup_text(self.text, "")

    def tearDown(self):
        self.fake.server.shutdown()

    def test_turn_fills_the_prompt_and_tags_the_call(self):
        toks = logos_llm.tokens_for("households", "turn", "")
        self.assertEqual(toks, ["food-storage", "count turtles-here"])
        self.fake.replies = ["I will MOVE."]
        kind, value = logos_llm.turn(ctx(7, "households", 12, toks, [3.0, 2]))
        self.assertEqual((kind, value), ("choice", "move"))
        path, headers, body = self.fake.requests[0]
        self.assertEqual(path, "/v1/messages")
        self.assertEqual(headers["X-Logos-Tag"], "agent=households 7; step=12")
        self.assertEqual(body["system"], "You are a household.")
        self.assertIn("You have 3 food and 2 neighbors.", body["messages"][-1]["content"])
        self.assertIn("exactly one of: stay, move", body["messages"][-1]["content"])

    def test_memory_keeps_the_last_turns(self):
        for i in range(3):
            self.fake.replies = ["stay"]
            logos_llm.turn(ctx(1, "households", i, [], []))
        body = self.fake.requests[-1][2]
        # Two past turns (four messages) and the new prompt.
        self.assertEqual(len(body["messages"]), 5)

    def test_failure_rules(self):
        # Retry: one unreadable reply, then a good one.
        self.fake.replies = ["perhaps", "stay"]
        self.assertEqual(logos_llm.turn(ctx(1, "households", 0, [], []))[1], "stay")
        self.assertEqual(len(self.fake.requests), 2)
        # Default: an out-of-range number gives the default without retrying.
        self.fake.replies = ["42"]
        self.assertEqual(logos_llm.turn(ctx(2, "farmers", 0, ["yield"], [3]))[1], 5)
        # Stop: the run stops with the reply shown.
        self.fake.replies = ["not json"]
        with self.assertRaises(logos_llm.BridgeError) as e:
            logos_llm.turn(ctx(3, "traders", 0, [], []))
        self.assertIn("'not json'", str(e.exception))
        self.fake.replies = ['Here: {"mood": "calm", "price": 4}']
        self.assertEqual(logos_llm.turn(ctx(3, "traders", 1, [], []))[1], [["mood", "calm"], ["price", 4]])

    def test_messages_reach_the_next_prompt(self):
        logos_llm.send(1, "households", 2, "households", "Rain is coming")
        with self.assertRaises(logos_llm.BridgeError):
            logos_llm.send(1, "households", 3, "farmers", "no")
        self.assertEqual(logos_llm.deliver(), 1)
        self.fake.replies = ["stay"]
        logos_llm.turn(ctx(2, "households", 1, [], []))
        self.assertIn("from households 1: Rain is coming", self.fake.requests[-1][2]["messages"][-1]["content"])

    def test_ollama_and_the_address_override(self):
        logos_llm.setup_text(self.text.replace('address = "' + self.fake.url + '"', 'address = ""'), self.fake.url + "/v1")
        self.fake.replies = ["hello"]
        self.assertEqual(logos_llm.ask(ctx(4, "herders", 0, [], [], "Hi?")), "hello")
        path, headers, body = self.fake.requests[0]
        self.assertEqual(path, "/api/chat")
        self.assertEqual(body["model"], "gemma4")
        self.assertFalse(body["stream"])
        self.assertEqual(logos_llm.override_name(self.text), "ollama-base-url")

    def test_recording_proxy_takes_precedence(self):
        logos_llm.setup_text(self.text.replace('address = "' + self.fake.url + '"', 'address = ""'), "")
        os.environ["LOGOS_LLM_PROXY"] = self.fake.url
        try:
            logos_llm.ask(ctx(1, "households", 0, [], [], "Hi"))
            logos_llm.ask(ctx(1, "herders", 0, [], [], "Hi"))
            logos_llm.decide(ctx(1, "households", 0, [], []), "raid")
            # An address of its own goes through the proxy to that address.
            logos_llm.setup_text(self.text, "")
            logos_llm.ask(ctx(1, "households", 0, [], [], "Hi"))
        finally:
            del os.environ["LOGOS_LLM_PROXY"]
        paths = [r[0] for r in self.fake.requests]
        host = self.fake.url.split("://")[1]
        self.assertEqual(paths, ["/anthropic/v1/messages", "/forward/http/localhost:11434/api/chat",
                                 "/typesafe/v1/systemone", f"/forward/http/{host}/v1/messages"])

    def test_decisions_through_each_provider(self):
        toks = logos_llm.tokens_for("households", "decision:migrate", "")
        self.assertEqual(toks, ["food-storage"])
        probs = logos_llm.decide(ctx(1, "households", 3, toks, [2]), "migrate")
        self.assertEqual([p[0] for p in probs], ["stay", "north", "south"])
        self.assertAlmostEqual(dict(probs)["north"], 0.7)
        path, headers, body = self.fake.requests[-1]
        self.assertEqual(path, "/v1/systemone")
        self.assertEqual(headers["Authorization"], f"Bearer {KEY}")
        self.assertEqual(body["questions"]["decision"]["criteria"]["north"], "Move north")
        self.assertEqual(body["state"], "Food 2.")
        self.assertTrue(logos_llm.picks("migrate"))
        self.assertEqual(logos_llm.probabilities(1, "households", "migrate"), probs)
        # OpenAI's Decisions API: same options, same kind of result.
        probs = logos_llm.decide(ctx(1, "households", 3, toks, [2]), "migrate-openai")
        self.assertEqual(self.fake.requests[-1][0], "/v1/decisions")
        self.assertEqual(max(probs, key=lambda p: p[1])[0], "south")
        self.assertFalse(logos_llm.picks("migrate-openai"))
        # A predicate through Jev and through the chat model.
        self.assertEqual(logos_llm.decide(ctx(1, "households", 3, [], []), "raid"), [[True, 0.8], [False, 1 - 0.8]])
        self.fake.replies = ['{"true": 0.25, "false": 0.75}']
        self.assertEqual(logos_llm.decide(ctx(1, "households", 3, [], []), "raid-chat"), [[True, 0.25], [False, 0.75]])

    def test_uneven_answers_are_scaled_or_refused(self):
        # Jev leaves "south" out: 0.7 + 0.15 sums to 0.85. The answer is scaled to 1,
        # rather than the missing 0.15 going to the last option, and the scaling is noted.
        self.fake.short = True
        probs = logos_llm.decide(ctx(1, "households", 3, ["food-storage"], [2]), "migrate")
        self.assertEqual([p[0] for p in probs], ["stay", "north", "south"])
        self.assertAlmostEqual(sum(p[1] for p in probs), 1.0, places=12)
        self.assertAlmostEqual(dict(probs)["north"], 0.7 / 0.85)
        self.assertEqual(dict(probs)["south"], 0.0)
        self.assertEqual(logos_llm.probabilities(1, "households", "migrate"), probs)
        [(who, name, step, total)] = logos_llm.adjustments()
        self.assertEqual((who, name, step), ("households 1", "migrate", 3))
        self.assertAlmostEqual(total, 0.85)
        # uneven = "error" stops instead.
        with self.assertRaises(logos_llm.BridgeError) as e:
            logos_llm.decide(ctx(1, "households", 4, [], []), "migrate-strict")
        self.assertIn("sum to 0.85", str(e.exception))
        # An answer summing to 1 is left as it is and not noted; a new setup clears the notes.
        self.fake.short = False
        logos_llm.decide(ctx(1, "households", 5, [], []), "migrate")
        self.assertEqual(len(logos_llm.adjustments()), 1)
        logos_llm.setup_text(self.text, "")
        self.assertEqual(logos_llm.adjustments(), [])

    def test_unusable_probabilities_stop_the_run(self):
        d = {}
        for bad in ([["a", 0.0], ["b", 0.0]], [["a", -0.1], ["b", 1.1]], [["a", float("nan")], ["b", 1.0]], [["a", "x"], ["b", 1.0]]):
            with self.assertRaises(logos_llm.BridgeError):
                logos_llm._even(bad, d, "d", "households 1", 0)
        self.assertEqual(logos_llm._even([["a", 0.25], ["b", 0.75]], d, "d", "households 1", 0), [["a", 0.25], ["b", 0.75]])
        self.assertEqual(logos_llm.adjustments(), [])

    def test_keys_only_from_the_environment(self):
        del os.environ["ANTHROPIC_API_KEY"]
        with self.assertRaises(logos_llm.BridgeError) as e:
            logos_llm.ask(ctx(1, "households", 0, [], [], "Hi"))
        self.assertIn("ANTHROPIC_API_KEY isn't set", str(e.exception))
        self.assertNotIn(KEY, self.text)

    def test_reads_settings_without_tomllib(self):
        parsed = logos_llm._MiniToml(self.text).parse()
        self.assertEqual(parsed["agents"]["households"]["options"], ["stay", "move"])
        self.assertEqual(parsed["decisions"]["migrate"]["options"][0], {"name": "stay", "description": "Keep farming here"})
        try:
            import tomllib
        except ImportError:  # Python 3.10: the fallback is all there is.
            return
        self.assertEqual(parsed, tomllib.loads(self.text))


class EmbeddingTest(BridgeTest):
    def test_openai_embedding_is_a_list_of_floats_tagged_like_a_chat_call(self):
        v = logos_llm.embed(ctx(3, "embedder", 4, [], [], "dry grass"))
        self.assertEqual(v, [0.1, 0.25, -0.5])
        path, headers, body = self.fake.requests[0]
        self.assertEqual(path, "/v1/embeddings")
        self.assertEqual(headers["X-Logos-Tag"], "agent=embedder 3; step=4")
        self.assertEqual(body, {"model": "text-embedding-3-small", "input": "dry grass", "encoding_format": "float"})
        self.assertEqual(headers["Authorization"], "Bearer " + KEY)

    def test_ollama_embedding_uses_the_named_embedding_model(self):
        v = logos_llm.embed(ctx(1, "herders", 0, [], [], "wet grass"))
        self.assertEqual(v, [1.0, 0.5])
        path, _, body = self.fake.requests[0]
        self.assertEqual((path, body), ("/api/embed", {"model": "all-minilm", "input": "wet grass"}))

    def test_a_provider_without_embeddings_says_so_and_sends_nothing(self):
        with self.assertRaises(logos_llm.BridgeError) as e:
            logos_llm.embed(ctx(1, "households", 0, [], [], "x"))
        self.assertIn("no embeddings API", str(e.exception))
        self.assertEqual(self.fake.requests, [])

    def test_cosine_has_the_bits_of_its_definition(self):
        a, b = [0.1, 0.2, 0.3, 0.4, 0.5], [0.5, 0.4, 0.3, 0.2, 0.1]
        import struct
        bits = struct.unpack("<Q", struct.pack("<d", logos_llm.cosine(a, b)))[0]
        # The same bits as the engine's llm:cosine (tests/llm_embed.rs).
        self.assertEqual(bits, 0x3FE45D1745D1745D)
        self.assertEqual(logos_llm.cosine([1, 0], [1, 0]), 1.0)
        self.assertEqual(logos_llm.cosine([1, 0], [-2, 0]), -1.0)
        with self.assertRaises(logos_llm.BridgeError):
            logos_llm.cosine([1, 2], [1])
        with self.assertRaises(logos_llm.BridgeError):
            logos_llm.cosine([0, 0], [1, 2])

    def test_the_sum_runs_from_the_first_place(self):
        # 1e16 + 1 + 1 is 1e16 added in this order and 1e16 + 2 in the other.
        self.assertEqual(logos_llm._dot([1e16, 1, 1], [1, 1, 1]), 1e16)

    def test_nearest_keeps_candidate_order_for_ties(self):
        c = [[0, 1], [1, 0], [2, 0], [1, 1]]
        self.assertEqual(logos_llm.nearest([1, 0], c, 3), [[1, 1.0], [2, 1.0], [3, 0.7071067811865475]])
        self.assertEqual(len(logos_llm.nearest([1, 0], c, 99)), 4)
        self.assertEqual(logos_llm.nearest([1, 0], [], 3), [])
        with self.assertRaises(logos_llm.BridgeError) as e:
            logos_llm.nearest([1, 0], [[0, 0]], 1)
        self.assertIn("candidate 0", str(e.exception))


class CopiesTest(unittest.TestCase):
    """NetLogo finds a model's includes beside it, so each example that uses the bridge holds a copy of it.
    This directory is the one source; every copy must equal it, byte for byte."""

    def test_every_copy_in_the_examples_equals_the_source(self):
        here = pathlib.Path(__file__).resolve().parent
        examples = here.parents[2] / "examples"
        if not examples.is_dir():
            self.skipTest("the examples are not beside the crates")
        found = 0
        for name in ("logos_llm.py", "logos-llm.nls"):
            for copy in sorted(examples.rglob(name)):
                found += 1
                self.assertEqual(copy.read_bytes(), (here / name).read_bytes(),
                                 f"{copy.relative_to(examples.parent)} differs from crates/logos-llm/bridge/{name}")
        self.assertGreater(found, 0)


if __name__ == "__main__":
    unittest.main()
