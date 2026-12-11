#!/usr/bin/env python3
"""A stand-in for the Logos JVM bridge, for working on the desktop app without NetLogo.

It speaks protocol 1 (protocol/PROTOCOL.md) well enough for the app's screens: handshake,
opening a model (the view's size is read from the file), commands, observe, runs with view
frames, agent state and observations, stop, dispose and shutdown. It does not run NetLogo
code: `setup` resets a pretend world of moving turtles, anything containing `go` advances it
by one tick, `print`/`show` echo their argument, and reporters read pretend values. It is a
development tool only; no test of NetLogo behavior may rely on it.

Use it by pointing the bridge client at it (see app/README.md):

    LOGOS_JAVA=app/dev/mock-bridge.py  LOGOS_NETLOGO_HOME=<folder with app/netlogo-7.0.4.jar>
    LOGOS_BRIDGE_JAR=<any file>
"""

import json
import math
import re
import struct
import sys
import threading
import time
import xml.etree.ElementTree as ET

out_lock = threading.Lock()
stdout = sys.stdout.buffer
stdin = sys.stdin.buffer


def send(kind, payload):
    with out_lock:
        stdout.write(struct.pack("<IB", len(payload) + 1, kind) + payload)
        stdout.flush()


def send_json(obj):
    send(1, json.dumps(obj).encode("utf-8"))


def reply(id_, result=None, error=None):
    msg = {"jsonrpc": "2.0", "id": id_}
    if error is not None:
        msg["error"] = error
    else:
        msg["result"] = result if result is not None else {}
    send_json(msg)


def notify(method, params):
    send_json({"jsonrpc": "2.0", "method": method, "params": params})


class Workspace:
    def __init__(self, wid, dims):
        self.id = wid
        self.min_px, self.max_px, self.min_py, self.max_py, self.patch_size = dims
        self.ticks = None
        self.globals = {}
        self.turtles = []
        self.run = None
        self.run_count = 0
        self.lock = threading.Lock()

    def setup(self):
        self.ticks = 0.0
        w = self.max_px - self.min_px + 1
        h = self.max_py - self.min_py + 1
        self.turtles = []
        for i in range(60):
            self.turtles.append([float(i), self.min_px + (i * 7.3) % w, self.min_py + (i * 3.1) % h, (i * 37) % 360])

    def go(self):
        if self.ticks is None:
            return
        self.ticks += 1
        w = self.max_px - self.min_px + 1
        h = self.max_py - self.min_py + 1
        for t in self.turtles:
            t[3] = (t[3] + 13 * math.sin(self.ticks / 7 + t[0])) % 360
            t[1] = self.min_px + ((t[1] - self.min_px + 0.4 * math.sin(math.radians(t[3]))) % w)
            t[2] = self.min_py + ((t[2] - self.min_py + 0.4 * math.cos(math.radians(t[3]))) % h)

    def view_frame(self, run, seq):
        pw = self.max_px - self.min_px + 1
        ph = self.max_py - self.min_py + 1
        s = max(1, int(round(self.patch_size)))
        width, height = pw * s, ph * s
        tk = self.ticks or 0
        row_colors = []
        pix = bytearray(width * height * 4)
        # Patches: a slow-moving pattern.
        for py in range(ph):
            for px in range(pw):
                g = int(60 + 40 * math.sin((px + tk) / 9) + 40 * math.cos((py - tk) / 11))
                color = (30, max(0, min(255, g + 60)), 40, 255)
                for yy in range(s):
                    base = ((py * s + yy) * width + px * s) * 4
                    pix[base:base + 4 * s] = bytes(color) * s
        # Turtles: small yellow squares.
        for t in self.turtles:
            cx = int((t[1] - self.min_px + 0.5) * s)
            cy = int((self.max_py - t[2] + 0.5) * s)
            for dy in range(-2, 3):
                for dx in range(-2, 3):
                    x, y = cx + dx, cy + dy
                    if 0 <= x < width and 0 <= y < height:
                        i = (y * width + x) * 4
                        pix[i:i + 4] = bytes((240, 220, 60, 255))
        ticks = float("nan") if self.ticks is None else self.ticks
        head = struct.pack("<BIIQd", 1, self.id, run, seq, ticks)
        return head + struct.pack("<II", width, height) + bytes(pix)

    def agent_frame(self, run, seq):
        pw = self.max_px - self.min_px + 1
        ph = self.max_py - self.min_py + 1
        n = len(self.turtles)
        ticks = float("nan") if self.ticks is None else self.ticks
        b = struct.pack("<BIIQd", 2, self.id, run, seq, ticks)
        b += bytes((1,))  # layout version 1
        b += struct.pack("<Iiiii", pw * ph, self.min_px, self.max_px, self.min_py, self.max_py)
        b += bytes((30, 120, 40, 255)) * (pw * ph)
        b += struct.pack("<I", n)
        cols = [[t[0] for t in self.turtles], [t[1] for t in self.turtles], [t[2] for t in self.turtles], [t[3] for t in self.turtles]]
        for col in cols:
            b += struct.pack(f"<{n}d", *col)
        b += bytes((240, 220, 60, 255)) * n
        b += struct.pack(f"<{n}d", *([1.0] * n))
        b += struct.pack(f"<{n}H", *([0] * n))
        b += struct.pack(f"<{n}H", *([1 if i % 3 == 0 else 0 for i in range(n)]))
        b += bytes(n)
        # Links: each turtle linked to the next (undirected, gray).
        m = max(0, n - 1)
        b += struct.pack("<I", m)
        b += struct.pack(f"<{m}d", *[self.turtles[i][0] for i in range(m)])
        b += struct.pack(f"<{m}d", *[self.turtles[i + 1][0] for i in range(m)])
        b += bytes((141, 141, 141, 255)) * m
        b += struct.pack(f"<{m}d", *([0.0] * m))
        b += struct.pack(f"<{m}H", *([0] * m))
        b += struct.pack(f"<{m}H", *([0] * m))
        b += bytes(m) + bytes(m)
        return b

    def report(self, r):
        r = r.strip()
        low = r.lower()
        if low == "ticks":
            if self.ticks is None:
                return None, {"code": 1002, "message": "The tick counter has not been started yet. Use RESET-TICKS."}
            return self.ticks, None
        if low in self.globals:
            return self.globals[low], None
        if low.startswith("count"):
            return float(len(self.turtles)), None
        m = re.match(r"\[\s*([\w\-?]+)\s*\]\s+of\s+turtle\s+(\d+)", low)
        if m:
            who = int(m.group(2))
            if who >= len(self.turtles):
                return {"nobody": True}, None
            t = self.turtles[who]
            var = m.group(1)
            values = {"who": t[0], "xcor": t[1], "ycor": t[2], "heading": t[3], "color": 45.0, "size": 1.0,
                      "shape": "default", "label": "", "label-color": 9.9, "breed": {"agentset": "turtles", "count": len(self.turtles)},
                      "hidden?": False, "pen-size": 1.0, "pen-mode": "up"}
            if var in values:
                return values[var], None
            return None, {"code": 1002, "message": f"TURTLES breed does not own variable {var.upper()}"}
        # The conformance recorder's world dump (cargo xtask conformance record): rows in its
        # encoding, one [0, value] cell per variable, with pretend values. Turtles without a
        # breed are the mock's turtles; patches are the view's; there are no links or breeds.
        if "logos-rec-value" in low:
            # The variables are the last `(list ...)`, with `(word breed)` for breed.
            names = re.findall(r"\(list ([^()]*)\)", low.replace("(word breed)", "breed"))
            cells = len(names[-1].split()) if names else 0
            def row(i):
                return [[0, float(i + j)] for j in range(cells)]
            if low.startswith("map"):
                if low.endswith('sort turtles with [(word breed) = "turtles"]'):
                    n = len(self.turtles)
                elif low.endswith("sort patches"):
                    n = (self.max_px - self.min_px + 1) * (self.max_py - self.min_py + 1)
                else:
                    n = 0
                return [row(i) for i in range(n)], None
            return row(0), None
        if low in ("true", "false"):
            return low == "true", None
        if re.match(r"^-?\d+(\.\d+)?$", low):
            return float(low), None
        # Anything else: a pretend number that changes with ticks.
        tk = self.ticks or 0
        return round(50 + 30 * math.sin(tk / 15 + len(r)), 4), None


workspaces = {}
next_ws = [1]
model_paths = {}
experiments = {}
next_exp = [1]


def load_experiment(ws, p):
    """Reads an experiment from the model's XML, or from a BehaviorSpace setup file when one is
    given (as headless NetLogo's --setup-file), and lists its runs in BehaviorSpace order."""
    root = ET.parse(p.get("file") or model_paths[ws.id]).getroot()
    for e in root.iter("experiment"):
        if e.attrib.get("name") != p["name"]:
            continue
        def value_sets(parent):
            out = []
            for v in parent:
                if v.tag == "constants":
                    out.extend(value_sets(v))
                elif v.tag == "enumeratedValueSet":
                    out.append((v.attrib["variable"], [x.attrib["value"] for x in v.iter("value")]))
                elif v.tag == "steppedValueSet":
                    first, step, last = (float(v.attrib[k]) for k in ("first", "step", "last"))
                    vals, x = [], first
                    while x <= last + 1e-9:
                        vals.append(repr(round(x, 10)).rstrip("0").rstrip(".") if x != int(x) else str(int(x)))
                        x += step
                    out.append((v.attrib["variable"], vals))
            return out
        import itertools
        outer = value_sets(e)
        subs = [value_sets(s) for s in e.iter("subExperiment")]
        # Each sub-experiment is crossed with the outer value sets it doesn't set, as
        # BehaviorSpace does; without sub-experiments the outer sets are crossed alone.
        names = [n for n, _ in outer]
        for sub in subs:
            names += [n for n, _ in sub if n not in names]
        variables = [(n, []) for n in names]
        combos = []
        for sub in subs or [[]]:
            own = dict(sub)
            sets = [own.get(n) or dict(outer).get(n) or [""] for n in names]
            combos.extend(itertools.product(*sets) if names else [()])
        reps = int(e.attrib.get("repetitions", "1"))
        seq = e.attrib.get("sequentialRunOrder", "true") == "true"
        runs = []
        if seq:
            for c in combos:
                runs.extend([c] * reps)
        else:
            for _ in range(reps):
                runs.extend(combos)
        cell = lambda t: {"value": float(t) if re.match(r"^-?\d+(\.\d+)?$", t) else t.strip('"'), "text": t.strip('"')}
        eid = next_exp[0]
        next_exp[0] += 1
        metrics = [m.text or "" for m in e.iter("metric")]
        experiments[eid] = {"metrics": metrics, "every": e.attrib.get("runMetricsEveryStep") == "true", "runs": runs, "names": [n for n, _ in variables]}
        return {"experiment": eid, "name": p["name"], "repetitions": reps, "sequentialRunOrder": seq,
                "runMetricsEveryStep": e.attrib.get("runMetricsEveryStep") == "true", "runMetricsCondition": "",
                "timeLimit": int(e.attrib.get("timeLimit", "0")), "exitCondition": (e.findtext("exitCondition") or ""),
                "preExperiment": "", "setup": e.findtext("setup") or "", "go": e.findtext("go") or "", "postRun": "",
                "postExperiment": "", "metrics": metrics, "variables": [n for n, _ in variables],
                "runs": [[dict(name=n, **cell(v)) for n, v in zip([n for n, _ in variables], c)] for c in runs],
                "worldDimensions": {"minPxcor": ws.min_px, "maxPxcor": ws.max_px, "minPycor": ws.min_py, "maxPycor": ws.max_py}}
    return None


def mock_llm_call(n, step, draw):
    """One language model call as a model's Python would make it: to Anthropic's API at
    ANTHROPIC_BASE_URL, through the environment's proxy settings. Returns the answer's text."""
    import os
    import urllib.request
    base = os.environ.get("ANTHROPIC_BASE_URL", "https://api.anthropic.com").rstrip("/")
    body = json.dumps({"model": "mock-model", "max_tokens": 20,
                       "messages": [{"role": "user", "content": f"run {n} step {step} draw {draw}"}]}).encode()
    req = urllib.request.Request(base + "/v1/messages", data=body, method="POST", headers={
        "content-type": "application/json", "anthropic-version": "2023-06-01",
        "x-api-key": os.environ.get("ANTHROPIC_API_KEY", ""), "x-logos-tag": f"agent=0; step={step}"})
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            out = json.loads(r.read())
        return "".join(b.get("text", "") for b in out.get("content", []))
    except Exception as e:  # The model would see the error; the run goes on.
        return f"error {e}"


def run_experiment(ws, p):
    e = experiments[p["experiment"]]
    n = p["runNumber"]
    steps = 15 + (n * 7) % 11
    time.sleep(0.4 + 0.05 * (n % 5))
    settings = [{"name": name, "value": v, "text": v} for name, v in zip(e["names"], e["runs"][n - 1])]
    # The seed Logos gives decides the pretend random numbers; without one they differ
    # every time, as an unseeded NetLogo run's do.
    import random
    rng = random.Random(p["seed"] if p.get("seed") is not None else time.time_ns())
    # A model whose code says "mock-llm" calls a language model twice per run, and its metric
    # depends on the answers.
    answer = 0
    try:
        code = open(model_paths[ws.id], encoding="utf-8").read()
    except OSError:
        code = ""
    if "mock-llm" in code:
        for step in (1, 2):
            answer += len(mock_llm_call(n, step, rng.randint(0, 999)))
    draw = rng.random()
    def cells(step):
        v = round(10 + step * 0.5 + (n % 7) + draw + answer, 6)
        return [{"value": v + i, "text": str(v + i)} for i in range(len(e["metrics"]))]
    measurements = [{"step": s, "values": cells(s)} for s in (range(steps + 1) if e["every"] else [steps])]
    return {"runNumber": n, "settings": settings, "reason": "completed", "steps": steps, "measurements": measurements,
            "errors": [], "elapsedMillis": 400.0}


def view_dims(path):
    try:
        root = ET.parse(path).getroot()
        v = root.find("widgets/view")
        if v is not None:
            a = v.attrib
            return (int(a.get("minPxcor", -16)), int(a.get("maxPxcor", 16)), int(a.get("minPycor", -16)),
                    int(a.get("maxPycor", 16)), float(a.get("patchSize", 13)))
    except Exception:
        pass
    return (-16, 16, -16, 16, 13.0)


def flow_markers(ws, proc):
    """Watching the flow: prints the `logos-flow-at` markers of `proc` in the
    recompiled code, in order, pausing after each as the real bridges do (`workspace.flowPause`).
    The mock runs no NetLogo, so this only shows the markers' order, not which statements run."""
    src = getattr(ws, "flow_source", None)
    if not src:
        return
    m = re.search(r"(?ims)^\s*to\s+" + re.escape(proc) + r"\b(.*?)^\s*end\b", src)
    if not m:
        return
    pause = getattr(ws, "flow_pause", 0) or 0
    for entry, steps in re.findall(r'logos-flow-at\s+"([^"]+)"\s+\[([^\]]*)\]', m.group(1)):
        steps = " ".join(steps.split())
        notify("workspace.output", {"workspace": ws.id, "text": f"@logos-flow {entry} [{steps}]\n", "outputArea": False})
        if isinstance(pause, (int, float)) and pause > 0:
            time.sleep(min(pause, 2.0))


def run_loop(ws, run_id, source, repeat, stream):
    view = stream.get("view")
    agents = stream.get("agents")
    observe = stream.get("observe")
    seq = {"v": 0, "a": 0}
    last = {"v": 0.0, "a": 0.0}

    def emit(force=False):
        now = time.time()
        if view and (force or now - last["v"] >= 1.0 / view.get("maxFps", 30)):
            send(2, ws.view_frame(run_id, seq["v"]))
            seq["v"] += 1
            last["v"] = now
        if agents and (force or now - last["a"] >= 1.0 / agents.get("maxFps", 30)):
            send(2, ws.agent_frame(run_id, seq["a"]))
            seq["a"] += 1
            last["a"] = now

    started = time.time()
    emit(force=True)
    iterations = 0
    reason = "completed"
    while True:
        if ws.run["stop"]:
            reason = "halted"
            break
        if repeat is not None and iterations >= repeat:
            reason = "completed"
            break
        if source.strip():
            if "go" in source:
                ws.go()
                flow_markers(ws, "go")
            time.sleep(0.02)
        iterations += 1
        emit()
        if observe and observe.get("reporters"):
            vals = []
            for r in observe["reporters"]:
                v, err = ws.report(r)
                vals.append({"error": err} if err else {"ok": v})
            notify("run.observed", {"workspace": ws.id, "run": run_id, "ticks": ws.ticks, "values": vals})
        if ws.ticks is not None and ws.ticks >= 2000:
            reason = "stopped"
            break
        cond = ws.run.get("stopWhen")
        if cond:
            v, err = ws.report(cond)
            if v is True:
                reason = "condition"
                break
        speed = ws.run.get("speed")
        if speed is not None:
            # A rough stand-in for NetLogo's pacing: slower toward -50.
            time.sleep(max(0.0, -speed) / 50.0 * 0.5 + (0.03 if speed <= 0 else 0.0))
    emit(force=True)
    with ws.lock:
        ws.run = None
    notify("run.finished", {"workspace": ws.id, "run": run_id, "reason": reason, "iterations": iterations,
                            "ticks": ws.ticks, "elapsedMillis": (time.time() - started) * 1000, "error": None})


def snapshot(ws, view, agents):
    """Protocol 1: frames with run number 0."""
    with ws.lock:
        ws.snapshots = getattr(ws, "snapshots", 0) + 1
        seq = ws.snapshots
    if view:
        send(2, ws.view_frame(0, seq))
    if agents:
        send(2, ws.agent_frame(0, seq))


def handle(msg):
    id_ = msg.get("id")
    method = msg.get("method")
    p = msg.get("params") or {}
    if method == "engine.hello":
        return reply(id_, {"protocolVersion": 1, "bridgeVersion": "mock-1", "netlogoVersion": "NetLogo 7.0.4 (mock bridge)",
                           "javaVersion": "none", "javaVendor": "mock-bridge.py", "extensionsDirs": [], "modelsDir": None})
    if method == "engine.shutdown":
        reply(id_, {})
        sys.exit(0)
    if method == "workspace.open":
        wid = next_ws[0]
        next_ws[0] += 1
        workspaces[wid] = Workspace(wid, view_dims(p["path"]))
        model_paths[wid] = p["path"]
        return reply(id_, {"workspace": wid, "modelVersion": "NetLogo 7.0.4", "compiled": True, "errors": []})
    ws = workspaces.get(p.get("workspace"))
    if method.startswith("workspace.") and ws is None:
        return reply(id_, error={"code": 1003, "message": "no such workspace"})
    if method == "workspace.command":
        src = p.get("source", "")
        # Protocol 1: during a run the bridge runs commands between two iterations; the
        # mock runs them at once.
        for line in src.splitlines() or [src]:
            low = line.strip().lower()
            m = re.match(r"set\s+([\w\-?]+)\s+(.*)", low)
            if m:
                val = m.group(2).strip()
                try:
                    ws.globals[m.group(1)] = float(val)
                except ValueError:
                    ws.globals[m.group(1)] = val.strip('"') if val not in ("true", "false") else val == "true"
            if "setup" in low or "clear-all" in low or "reset-ticks" in low:
                ws.setup()
                if re.search(r"\bsetup\b", low):
                    flow_markers(ws, "setup")
            if re.search(r"\bgo\b", low):
                ws.go()
                flow_markers(ws, "go")
            m = re.match(r"(output-)?(print|show|type|write)\s+(.*)", line.strip())
            if m:
                value, err = ws.report(m.group(3))
                text = m.group(3) if err or value is None else (
                    int(value) if isinstance(value, float) and value.is_integer() else value)
                prefix = "observer: " if m.group(2) == "show" else ""
                notify("workspace.output", {"workspace": ws.id, "text": f"{prefix}{text}\n",
                                            "outputArea": bool(m.group(1))})
            if low == "error":
                return reply(id_, error={"code": 1001, "message": "Nothing named ERROR has been defined.", "data": {"span": {"start": 0, "end": 5, "file": None}}})
        snap = p.get("snapshot") or {}
        if ws.run is None:
            snapshot(ws, snap.get("view", False), snap.get("agents", False))
        return reply(id_, {})
    if method == "workspace.snapshot":
        snapshot(ws, p.get("view", True), p.get("agents", False))
        return reply(id_, {})
    if method == "workspace.runSettings":
        with ws.lock:
            if ws.run is None:
                return reply(id_, {"applied": False})
            if "speed" in p:
                ws.run["speed"] = p["speed"]
            if "stopWhen" in p:
                ws.run["stopWhen"] = p["stopWhen"]
        return reply(id_, {"applied": True})
    if method == "workspace.plots":
        return reply(id_, {"plots": []})
    if method == "workspace.flowPause":
        ws.flow_pause = p.get("seconds", 0)
        return reply(id_, {})
    if method == "workspace.recompile":
        if not p.get("dryRun", False):
            ws.flow_source = p.get("source", "")
        return reply(id_, {"applied": not p.get("dryRun", False), "worldCleared": False, "losses": []})
    if method == "workspace.observe":
        vals = []
        for r in p.get("reporters", []):
            v, err = ws.report(r)
            vals.append({"error": err} if err else {"ok": v})
        return reply(id_, {"ticks": ws.ticks, "values": vals})
    if method == "workspace.run":
        with ws.lock:
            if ws.run is not None:
                return reply(id_, error={"code": 1005, "message": "busy", "data": {"run": ws.run["id"]}})
            ws.run_count += 1
            ws.run = {"id": ws.run_count, "stop": False, "speed": p.get("speed"), "stopWhen": p.get("stopWhen")}
            run_id = ws.run_count
        reply(id_, {"run": run_id})
        threading.Thread(target=run_loop, args=(ws, run_id, p.get("source", ""), p.get("repeat"), p.get("stream") or {}), daemon=True).start()
        return
    if method == "workspace.stop":
        with ws.lock:
            if ws.run is not None:
                ws.run["stop"] = True
        return reply(id_, {})
    if method == "workspace.dispose":
        with ws.lock:
            if ws.run is not None:
                ws.run["stop"] = True
        workspaces.pop(ws.id, None)
        return reply(id_, {})
    if method == "experiment.load":
        return reply(id_, load_experiment(ws, p))
    if method == "experiment.run":
        return reply(id_, run_experiment(ws, p))
    if method == "experiment.command":
        return reply(id_, {"error": None})
    if method == "experiment.close":
        return reply(id_, {})
    if method == "workspace.program":
        return reply(id_, {"globals": [], "interfaceGlobals": [], "turtlesOwn": [], "patchesOwn": [], "linksOwn": [], "breeds": [], "procedures": []})
    if method == "engine.primitives":
        # A few names of each class, with their inputs, so highlighting and the full parse can
        # be tried; not NetLogo's table, and not checked against it.
        # Wildcard is any value (number to nobody), not the repeatable or optional bits.
        N, B, S, L, AS, A, NB, CMD, REP, REF, CB, RB, REPT, OPT, SYM, W = (
            1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096, 8192, 32768, 127)

        def prim(name, kind, args=(), returns=None, prec=None, left=None, default=None, minimum=None, variadic=False):
            t = lambda m: {"name": "type", "mask": m}
            n = len(args)
            return {"name": name, "kind": kind, "left": t(left) if left is not None else None,
                    "args": [t(a) for a in args], "returns": t(returns) if returns is not None else None,
                    "defaultArgCount": n if default is None else default,
                    "minimumArgCount": (n if default is None else default) if minimum is None else minimum,
                    "variadic": variadic, "precedence": (0 if kind == "command" else 10) if prec is None else prec,
                    "isRightAssociative": False, "agentClass": "OTPL", "blockAgentClass": None,
                    "introducesContext": False, "canBeConcise": False, "extension": None}
        cmd_args = {
            "show": [W], "print": [W], "ask": [AS | A, CB], "set": [REF, W], "let": [SYM, W],
            "create-turtles": [N, CB | OPT], "crt": [N, CB | OPT], "hatch": [N, CB | OPT],
            "if": [B, CB], "ifelse": [B, CB, CB], "foreach": [L, CMD], "repeat": [N, CB], "while": [RB, CB],
            "move-to": [A], "fd": [N], "rt": [N], "lt": [N], "setxy": [N, N], "report": [W], "file-open": [S],
            "set-default-shape": [AS, S], "with-local-randomness": [CB], "random-seed": [N],
            "create-link-with": [A, CB | OPT], "plot": [N], "set-current-plot": [S], "carefully": [CB, CB],
            "error": [W], "wait": [N], "type": [W], "write": [W], "output-print": [W],
        }
        optional_block = {"create-turtles", "crt", "hatch", "create-link-with"}
        cmds = ["show", "print", "ask", "set", "let", "create-turtles", "crt", "clear-all", "ca",
                "reset-ticks", "tick", "if", "ifelse", "foreach", "repeat", "while", "die", "move-to",
                "fd", "rt", "lt", "setxy", "hatch", "report", "stop", "file-open", "file-close",
                "hide-turtle", "show-turtle", "set-default-shape", "with-local-randomness", "random-seed",
                "create-link-with", "plot", "set-current-plot", "clear-all-plots", "carefully", "error",
                "wait", "type", "write", "output-print"]
        rep_args = {
            "count": ([AS], N), "one-of": ([AS | L], W), "random": ([N], N), "random-float": ([N], N),
            "mean": ([L], N), "max": ([L], N), "min": ([L], N), "sum": ([L], N), "item": ([N, L | S], W),
            "length": ([L | S], N), "list": ([W, W], L), "patch": ([N, N], A), "turtles": ([], AS),
            "patches": ([], AS), "links": ([], AS), "ticks": ([], N), "any?": ([AS], B), "neighbors": ([], AS),
            "distance": ([A], N), "not": ([B], B), "file-read": ([], W), "round": ([N], N), "int": ([N], N),
            "patch-set": ([W], AS), "turtle-set": ([W], AS), "scale-color": ([N, N, N, N], N),
            "sort": ([AS | L], L), "map": ([REP, L], L), "filter": ([REP, L], L), "reduce": ([REP, L], W),
            "first": ([L | S], W), "last": ([L | S], W), "but-first": ([L | S], W), "lput": ([W, L], L),
            "fput": ([W, L], L), "abs": ([N], N), "exp": ([N], N), "ln": ([N], N), "sqrt": ([N], N),
            "variance": ([L], N), "other": ([AS], AS), "myself": ([], A), "self": ([], A),
            "max-one-of": ([AS, RB], A), "min-one-of": ([AS, RB], A), "n-values": ([N, REP], L),
            "position": ([W, L | S], W), "replace-item": ([N, L | S, W], W), "sublist": ([L, N, N], L),
            "member?": ([W, L | S | AS], B), "word": ([W, W], S), "precision": ([N, N], N),
            "is-list?": ([W], B), "empty?": ([L | S], B), "ifelse-value": ([B, RB, RB], W),
            "my-links": ([], AS), "link-neighbors": ([], AS), "link-neighbor?": ([A], B), "neighbors4": ([], AS),
            "random-xcor": ([], N), "random-ycor": ([], N),
        }
        variadic = {"list", "word", "patch-set", "turtle-set"}
        infix = [("of", RB, [AS | A], W, 11), ("with", AS, [RB], AS, 12), ("in-radius", AS, [N], AS, 12),
                 ("and", B, [B], B, 4), ("or", B, [B], B, 4), ("+", N, [N], N, 7), ("-", N, [N], N, 7),
                 ("*", N, [N], N, 8), ("/", N, [N], N, 8), ("^", N, [N], N, 9), ("<", W, [W], B, 6),
                 (">", W, [W], B, 6), ("<=", W, [W], B, 6), (">=", W, [W], B, 6), ("=", W, [W], B, 5),
                 ("!=", W, [W], B, 5)]
        prims = [prim(c, "command", cmd_args.get(c, []),
                      default=(len(cmd_args[c]) if c in cmd_args else 0),
                      minimum=(len(cmd_args[c]) - 1 if c in optional_block else None)) for c in cmds]
        prims += [prim(r, "reporter", a, ret, variadic=r in variadic) for r, (a, ret) in rep_args.items()]
        prims += [prim(n, "reporter", a, ret, prec, left) for n, left, a, ret, prec in infix]
        breed = [dict(prim("create-<breeds>", "command", [N, CB | OPT], minimum=1), breedKind="turtle"),
                 dict(prim("hatch-<breeds>", "command", [N, CB | OPT], minimum=1), breedKind="turtle"),
                 dict(prim("<breeds>", "reporter", [], AS), breedKind="turtle"),
                 dict(prim("<breeds>-here", "reporter", [], AS), breedKind="turtle")]
        return reply(id_, {"netlogoVersion": "NetLogo 7.0.4 (mock)",
                           "primitives": prims,
                           "agentVariables": {"observer": [], "patch": [{"name": "PCOLOR", "type": {"name": "number", "mask": 1}}],
                                              "turtle": [{"name": n, "type": {"name": "number", "mask": 1}} for n in ("XCOR", "YCOR", "COLOR", "SIZE", "WHO")],
                                              "link": []},
                           "constants": [{"name": n, "value": True} for n in ("true", "false", "nobody", "red", "green", "blue", "brown", "black", "white")],
                           "keywords": ["to", "to-report", "end", "globals", "breed", "turtles-own", "patches-own", "extensions"],
                           "breedPrimitives": breed,
                           # Masks as NetLogo's Syntax class numbers them, so the table loads.
                           "typeMasks": {"number": 1, "boolean": 2, "string": 4, "list": 8, "agentset": 16,
                                         "agent": 32, "nobody": 64, "command": 128, "reporter": 256,
                                         "reference": 512, "commandBlock": 1024, "reporterBlock": 2048,
                                         "repeatable": 4096, "optional": 8192, "codeBlock": 16384,
                                         "symbol": 32768, "wildcard": 127, "commandPrecedence": 0,
                                         "normalPrecedence": 10}})
    if method == "workspace.check":
        return reply(id_, {"errors": []})
    return reply(id_, error={"code": -32601, "message": f"the mock bridge has no {method}"})


def main():
    while True:
        head = stdin.read(4)
        if len(head) < 4:
            return
        (length,) = struct.unpack("<I", head)
        body = stdin.read(length)
        if len(body) < length:
            return
        if body[0] != 1:
            continue
        handle(json.loads(body[1:].decode("utf-8")))


if __name__ == "__main__":
    main()
