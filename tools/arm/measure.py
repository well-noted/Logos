#!/usr/bin/env python3
"""Checks Logos on ARM against Intel: the same worlds, and how fast.

  measure.py worlds EXE MODELS OUT.tsv [--jit]     every model's world after setup and each step
  measure.py speed MODELS OUT.json NAME=EXE[,VAR=VALUE]...   times each program on each model
  measure.py compare OUT.md A.tsv B.tsv...         every file against the first

`worlds` and `speed` are the examples of logos-native-bridge. The speed runs take the programs in
turn on each model, twice, the second time in the other order, so nothing else on the machine
falls on one of them alone.
"""

import json
import math
import os
import re
import statistics
import subprocess
import sys
import tempfile
from pathlib import Path

ENGINE = ("LOGOS_JIT", "LOGOS_JIT_WARM", "LOGOS_JIT_SYNC", "LOGOS_NATIVE_CLOSURES")


def models(folder: str) -> list[Path]:
    found = sorted(Path(folder).rglob("*.nlogox"))
    if not found:
        sys.exit(f"no models in {folder}")
    return found


def environment(extra: dict[str, str]) -> dict[str, str]:
    env = {k: v for k, v in os.environ.items() if k not in ENGINE}
    return {**env, "LOGOS_HUBNET_ADDRESS": "127.0.0.1", **extra}


def start(command: list[str], extra: dict[str, str]) -> tuple[int, str]:
    try:
        done = subprocess.run(command, env=environment(extra), capture_output=True, timeout=180)
    except subprocess.TimeoutExpired:
        return -1, "took more than 180 s"
    return done.returncode, (done.stdout + done.stderr).decode("utf-8", "replace")


def worlds(exe: str, folder: str, out: str, jit: bool) -> None:
    extra = {"LOGOS_NATIVE_CLOSURES": "1", "LOGOS_JIT": "0"}
    if jit:
        extra = {"LOGOS_NATIVE_CLOSURES": "1", "LOGOS_JIT": "1", "LOGOS_JIT_WARM": "0", "LOGOS_JIT_SYNC": "1"}
    lines, failed, code = [], 0, 0
    with tempfile.TemporaryDirectory() as tmp:
        for model in models(folder):
            record = Path(tmp, "world.txt")
            record.unlink(missing_ok=True)
            status, said = start(
                [exe, "--one", str(model), "--name", model.stem, "--out", str(record), "--steps", "50", "--seconds", "20"],
                extra,
            )
            text = record.read_text(encoding="utf-8") if record.is_file() else ""
            if status != 0 or not text:
                failed += 1
                print(f"{model.stem}: did not run ({status}): {said.strip()[-200:]}")
                continue
            code += "code functions" in text
            for line in text.splitlines():
                if re.match(r"(setup|\d+|printed) ", line):
                    step, hashes = line.split(" ", 1)
                    lines.append(f"{model.stem}\t{step}\t{hashes}")
    Path(out).write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"{out}: {len(lines)} worlds, {failed} models did not run, machine code in {code} models")
    if failed or (jit and not code):
        sys.exit(1)


def speed(folder: str, out: str, programs: list[str]) -> None:
    ways = []
    for program in programs:
        name, rest = program.split("=", 1)
        exe, *settings = rest.split(",")
        ways.append((name, exe, dict(s.split("=", 1) for s in settings)))
    results: dict[str, dict[str, list[float]]] = {}
    for model in models(folder):
        per = results.setdefault(model.stem, {})
        for order in (ways, ways[::-1]):
            for name, exe, extra in order:
                command = [exe, "--one", str(model), "--name", model.stem, "--budget", "0.7"]
                status, said = start(command, extra)
                found = re.search(r"^result (.*)$", said, re.M)
                run = json.loads(found[1]) if found else {}
                timing = run.get("timing")
                if status != 0 or not timing or run.get("clockDriven"):
                    print(f"{model.stem}, {name}: not timed ({status}, {run.get('verdict')}, {run.get('error')})")
                    continue
                steps = timing.get("otherSteps") or [timing["steps"]] * len(timing["seconds"])
                per.setdefault(name, []).extend(s / max(n, 1) for s, n in zip(timing["seconds"], steps))
    Path(out).write_text(json.dumps(results, indent=1), encoding="utf-8")
    first, others = ways[0][0], [w[0] for w in ways[1:]]
    print("Milliseconds a step (median), and how many times the time of the first.\n")
    print("| Model | " + " | ".join([first, *others]) + " |")
    print("| :--- |" + " ---: |" * len(ways))
    ratios: dict[str, list[float]] = {n: [] for n in others}
    for model, per in results.items():
        if first not in per:
            continue
        base = statistics.median(per[first])
        cells = [f"{base * 1000:.3f}"]
        for name in others:
            if name not in per:
                cells.append("not timed")
                continue
            time = statistics.median(per[name])
            ratios[name].append(time / base)
            cells.append(f"{time * 1000:.3f} ({time / base:.2f}x)")
        print(f"| {model} | " + " | ".join(cells) + " |")
    print()
    for name, values in ratios.items():
        if values:
            mean = math.exp(statistics.fmean(map(math.log, values)))
            print(f"- {name} takes {mean:.2f} times as long as {first} (geometric mean, {len(values)} models, {min(values):.2f} to {max(values):.2f})")
    if not any(ratios.values()):
        sys.exit("nothing was timed")


def read(path: str) -> dict[tuple[str, str], str]:
    rows = (line.split("\t") for line in Path(path).read_text(encoding="utf-8").splitlines())
    return {(m, s): h for m, s, h in rows}


def compare(out: str, base: str, others: list[str]) -> None:
    reference, bad = read(base), 0
    say = [f"### The same worlds as {Path(base).stem}?", ""]
    for other in others:
        got = read(other)
        both = [k for k in reference if k in got and k[1] != "printed"]
        differ: dict[str, str] = {}
        for k in both:
            if reference[k] != got[k]:
                differ.setdefault(k[0], k[1])
        names = {k[0] for k in both}
        missing = {k[0] for k in reference} - names
        say.append(f"- {Path(other).stem}: {len(names) - len(differ)} of {len(names)} models identical, {len(both)} worlds compared")
        say += [f"  - {m}: first differs at {s}" for m, s in differ.items()]
        say += [f"  - {m}: nothing to compare" for m in sorted(missing)]
        bad += len(differ) + len(missing) + (not both)
    text = "\n".join(say) + "\n"
    Path(out).write_text(text, encoding="utf-8")
    print(text)
    if bad:
        sys.exit(1)


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    match sys.argv[1:]:
        case ["worlds", exe, folder, out, *rest]:
            worlds(exe, folder, out, "--jit" in rest)
        case ["speed", folder, out, *programs] if programs:
            speed(folder, out, programs)
        case ["compare", out, base, *others] if others:
            compare(out, base, others)
        case _:
            sys.exit(__doc__)
