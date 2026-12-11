"""A stand-in for a decision API, for tests of the model hook: no network beyond 127.0.0.1, no model.

It answers POST /v1/systemone (the shape of TypeSafe's decision API: the request has `state` and
`questions.decision` with options as `criteria`; the reply has `answers.decision.probabilities`)
with fixed probabilities worked out from the state text, and counts and keeps every request.

    python tools/stand_in_decider.py [PORT]      (PORT 0 picks a free one; prints it)

As a module: `serve()` returns (server, calls) with the server already running in a thread.
"""
import json
import re
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


def probabilities(state, names, question):
    """About 70 percent on one option and the rest spread evenly: for the investment, a fifth of what
    the canal needs to reach 66, rounded up; for the water target, 300 units."""
    if question.startswith("How many"):
        m = re.search(r"Canal condition now: ([0-9.]+)", state)
        level = float(m.group(1)) if m else 75.0
        want = str(max(0, -(-int(66 - level) // 5)))
    else:
        want = "300"
    if want not in names:
        want = names[0]
    rest = 0.3 / (len(names) - 1)
    return {n: (0.7 if n == want else rest) for n in names}


def serve(port=0):
    calls = []

    class H(BaseHTTPRequestHandler):
        def log_message(self, *a):
            pass

        def do_POST(self):
            body = json.loads(self.rfile.read(int(self.headers["content-length"])))
            calls.append(body)
            q = body["questions"]["decision"]
            names = list(q["criteria"])
            probs = probabilities(body["state"], names, q["instructions"])
            out = {"model": "stand-in", "answers": {"decision": {"type": "choice", "choice": max(probs, key=probs.get),
                   "confidence": max(probs.values()), "probabilities": probs}}, "usage": {"input_tokens": 1, "output_tokens": 1}}
            data = json.dumps(out).encode()
            self.send_response(200)
            self.send_header("content-type", "application/json")
            self.send_header("content-length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

    server = ThreadingHTTPServer(("127.0.0.1", port), H)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server, calls


if __name__ == "__main__":
    srv, _ = serve(int(sys.argv[1]) if len(sys.argv) > 1 else 0)
    print(srv.server_address[1], flush=True)
    threading.Event().wait()
