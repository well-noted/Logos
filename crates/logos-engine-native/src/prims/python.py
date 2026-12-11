# The native engine's side of the `py` extension: it runs the code the
# engine sends and answers with what the code reports. The engine starts it as
# `python <the setup's arguments> -c <this script> <token>`, in the model's folder
# (`prims/external.rs` has the protocol).
#
# Each request is a line of JSON on standard input: {"kind": "run", "code": ...},
# {"kind": "eval", "code": ...} or {"kind": "set", "name": ..., "value": ...}. Each answer is
# a line on standard output: the token, 1 (the one end of output that comes with it), and then
# {"done": true}, {"value": ...} or {"error": <the exception as text>}; the first,
# {"ready": true}, says the script runs. What the code prints goes to standard error, and a
# line that ends with the token ends the output of each request.
#
# The code runs with names of its own, which start empty, as in NetLogo's extension. A value
# goes to the engine as Python's json module writes it, with what the module can't write
# turned into what it can, as NetLogo's extension turns it (its documentation, and research
# into its source; no code taken): a whole number into an int, another number into a
# float, a mapping into a dict, and anything with a length that can be iterated into a list.

import json
import numbers
import os
import sys

try:
    from collections.abc import Mapping
except ImportError:
    from collections import Mapping


def plain(value):
    """What json can write in place of a value it can't."""
    if isinstance(value, numbers.Integral):
        return int(value)
    if isinstance(value, numbers.Number):
        return float(value)
    if isinstance(value, Mapping):
        return dict(value)
    if hasattr(value, "__len__") and hasattr(value, "__iter__"):
        return list(value)
    # json's own error, in this Python's words.
    return json.JSONEncoder().default(value)


def serve(token):
    requests = os.fdopen(os.dup(0), "rb")
    answers = os.fdopen(os.dup(1), "wb")
    marks = os.fdopen(os.dup(2), "wb")
    # The code reads nothing, and what it writes to standard output goes with standard error.
    nothing = os.open(os.devnull, os.O_RDONLY)
    os.dup2(nothing, 0)
    os.close(nothing)
    os.dup2(2, 1)
    for stream in (sys.stdout, sys.stderr):
        try:
            stream.reconfigure(encoding="utf-8", line_buffering=True)
        except (AttributeError, ValueError):
            pass
    sys.path.insert(0, os.getcwd())
    names = {}

    def answer(text):
        for stream in (sys.stdout, sys.stderr):
            try:
                stream.flush()
            except Exception:
                pass
        marks.write((token + "\n").encode("utf-8"))
        marks.flush()
        answers.write((token + "1" + text + "\n").encode("utf-8"))
        answers.flush()

    answer('{"ready": true}')
    while True:
        line = requests.readline()
        if not line:
            break
        request = json.loads(line.decode("utf-8"))
        try:
            kind = request["kind"]
            if kind == "run":
                exec(request["code"], names)
                text = '{"done": true}'
            elif kind == "eval":
                value = eval(request["code"], names)
                text = '{"value": ' + json.dumps(value, default=plain) + "}"
            else:
                names[request["name"]] = request["value"]
                text = '{"done": true}'
        except Exception as e:
            try:
                message = str(e)
            except Exception:
                message = type(e).__name__
            text = json.dumps({"error": message})
        answer(text)


serve(sys.argv[1])
