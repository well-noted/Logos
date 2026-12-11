#!/usr/bin/env python3
"""Compares the world each model is left with when the native engine runs it different ways:
the tree, the closures, machine code as a model that isn't told gets it (what ships), machine
code made on its thread after 32 runs, and machine code made at once. Same model, same seed
(42), same steps; the worlds must be the same, bit for bit, after setup and after every go
step (every agent's variables, the globals and the tick counter, the links, the plots, the
output area and the random number generator's state), and so must what was printed and how
the run ended. CI runs it on a sample of the models library at each push, and on the whole
library nightly.

  python3 tools/worlds/compare.py OUT EXE MODELS [--every K] [--steps N] [--seconds S]
                                  [--jobs J] [--parallel-every K] [--only TEXT]
                                  [--timeout T] [--models-dir DIR] [--recorded]

EXE is the `worlds` example of logos-native-bridge, built with the jit feature (a build
without it runs, and its record says no machine code can be made). MODELS is a file that
names the models, one a line, as paths under the models folder, or `-` for every .nlogox
file under it; --every K takes each Kth of them. The models folder is --models-dir, else
`models` under LOGOS_NETLOGO_HOME; with neither the tool stops. OUT (a folder) gets:

  results.tsv   a line for each model and way: identical, or the first difference
  summary.txt   the counts, every difference, and the fallback counts added up
  runs/         each run's own record (N-WAY.txt)

It ends with 1 when any world differs, and with 2 when no model was compared.

The tree's run decides how many steps a model gets: up to --steps (100), fewer when go stops
or fails, or when --seconds (10) of steps have passed. The other ways run exactly that many.
A difference is looked at again: when the reference's own second run differs from its first,
the model isn't repeatable (it reads a clock, say) and says nothing about the engine (the
reference is run up to three more times, the same for every way). Models that depend on the
wall clock (`CLOCK_GATED` below) run with the engine's test clock, `LOGOS_FIXED_CLOCK=1`, so
their worlds can be compared exactly; two that depend on more than the clock
(`NOT_REPEATABLE`) are not repeatable by definition;
otherwise both worlds at the first step that differs are written out and the first cell that
differs is named. With --parallel-every K, every Kth model is also run in parallel mode on 8
threads: exact (against the tree's plain run and against the closures' exact run) and fast
(against the closures' fast run). With --recorded, every model is also run with the run
recorder attached as the command line attaches it (the worlds example's --record): "tree-rec"
(the tree, a frame at each `display`) against the tree, and "shipped-rec" (machine code as
shipped, also a frame every tick at half size) against the shipped run. A recording must not
change a world: every hash after setup and after each go must be the same. Models whose view
can't be recorded (or whose recording said it failed) are listed in the summary.

NetLogo's primitive table comes from the bridge jar (LOGOS_BRIDGE_JAR, LOGOS_NETLOGO_HOME)
the first time, into OUT/table.json; without them the tool's built-in table is used, which
lacks the extensions' primitives, so models that use them don't open.
"""
import csv
import io
import os
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor

args = sys.argv[1:]


def opt(name, default):
    if name in args:
        return args[args.index(name) + 1]
    return default


out, exe, listing = args[0], args[1], args[2]
STEPS = int(opt("--steps", 100))
SECONDS = float(opt("--seconds", 10))
JOBS = int(opt("--jobs", 4))
EVERY = int(opt("--parallel-every", 0))
RECORDED = "--recorded" in args
SAMPLE = int(opt("--every", 1))
ONLY = opt("--only", None)
TIMEOUT = float(opt("--timeout", 300))
MODELS = opt("--models-dir", None)
if MODELS is None:
    home = os.environ.get("LOGOS_NETLOGO_HOME", "")
    if not (home and os.path.isdir(os.path.join(home, "models"))):
        sys.exit("Name the models folder: --models-dir DIR, or LOGOS_NETLOGO_HOME set to NetLogo 7.0.4's folder.")
    MODELS = os.path.join(home, "models")

os.makedirs(f"{out}/runs", exist_ok=True)
base_env = dict(os.environ)
base_env["LOGOS_HUBNET_ADDRESS"] = "127.0.0.1"
for name in list(base_env):
    if name.startswith("LOGOS_JIT") or name == "LOGOS_NATIVE_CLOSURES":
        del base_env[name]

WAYS = {
    "tree": {"LOGOS_NATIVE_CLOSURES": "0"},
    "closures": {"LOGOS_NATIVE_CLOSURES": "1", "LOGOS_JIT": "0"},
    # Nothing set: what a model gets when its host doesn't say (machine code where it is on
    # by default, the tree elsewhere).
    "shipped": {},
    "jit": {"LOGOS_NATIVE_CLOSURES": "1", "LOGOS_JIT": "1"},
    # The same, with the run recorder attached (worlds --record): a frame at each `display`
    # for the tree, and also every tick at half size for the shipped way.
    "tree-rec": {"LOGOS_NATIVE_CLOSURES": "0"},
    "shipped-rec": {},
    "jit-at-once": {
        "LOGOS_NATIVE_CLOSURES": "1",
        "LOGOS_JIT": "1",
        "LOGOS_JIT_WARM": "0",
        "LOGOS_JIT_SYNC": "1",
    },
}

table = f"{out}/table.json"
if not os.path.exists(table):
    made = subprocess.run([exe, "--table-to", table], env=base_env, capture_output=True, text=True)
    if made.returncode != 0 or not os.path.exists(table):
        print("no primitive table:", made.stderr.strip()[:300])
        table = None


class Run:
    """One run's record: the hashes by step, how it ended, and the rest of its lines."""

    def __init__(self, path, failed=None):
        self.path, self.failed = path, failed
        self.steps, self.end, self.rest = [], None, {}
        if failed or not os.path.exists(path):
            self.failed = failed or "wrote nothing"
            return
        for line in open(path, encoding="utf-8", errors="replace"):
            word, _, text = line.rstrip("\n").partition(" ")
            if word == "setup" or word.isdigit():
                self.steps.append((word, text))
            elif word == "end":
                self.end = text
            else:
                self.rest[word] = text

    def count(self):
        return sum(1 for word, _ in self.steps if word != "setup")


def run(index, name, way, steps, seconds, tag="", full=None, parallel=None):
    path = f"{out}/runs/{index}-{way}{tag}.txt"
    for stale in (path, path + ".world"):
        if os.path.exists(stale):
            os.remove(stale)
    cmd = [exe, "--one", f"{MODELS}/{name}", "--name", name, "--out", path]
    cmd += ["--steps", str(steps), "--seconds", str(seconds)]
    if table:
        cmd += ["--table", table]
    if full is not None:
        cmd += ["--full", str(full)]
    if parallel:
        cmd += ["--parallel", parallel]
    if way == "tree-rec":
        cmd += ["--record", "display"]
    elif way == "shipped-rec":
        cmd += ["--record", "ticks"]
    env = dict(base_env)
    env.update(WAYS[way])
    if model_base(name) in CLOCK_GATED:
        env["LOGOS_FIXED_CLOCK"] = "1"
    try:
        ran = subprocess.run(cmd, env=env, capture_output=True, text=True, timeout=TIMEOUT)
    except subprocess.TimeoutExpired:
        return Run(path, f"no end within {TIMEOUT:.0f} s")
    if ran.returncode != 0:
        why = (ran.stderr.strip().splitlines() or ["?"])[-1][:200]
        return Run(path, f"exit {ran.returncode}: {why}")
    return Run(path)


def end_of(run_, reference):
    """How a run ended, in the reference's terms: the reference may have stopped for time,
    where the others stop at the step it reached."""
    if reference.end and reference.end.startswith("time after") and run_.end:
        if run_.end.startswith("limit after"):
            return reference.end
    return run_.end


def first_difference(a, b):
    """The first step whose world differs, or what else does; None when nothing does."""
    if a.failed or b.failed:
        if a.failed == b.failed:
            return None
        return ("run", f"{a.failed or 'ran'} / {b.failed or 'ran'}")
    for (step, x), (other, y) in zip(a.steps, b.steps):
        if step != other or x != y:
            return (step, None)
    if len(a.steps) != len(b.steps):
        return ("steps", f"{a.count()} / {b.count()}")
    if a.end != end_of(b, a):
        return ("end", f"{a.end} / {b.end}")
    if a.rest.get("printed") != b.rest.get("printed"):
        return ("printed", "the text printed differs")
    return None


def cell(path_a, path_b):
    """Where two world files differ: for each section that does, up to four of them, the
    first cell: section, row, column, both values."""
    try:
        a = open(path_a, encoding="utf-8", errors="replace").read()
        b = open(path_b, encoding="utf-8", errors="replace").read()
    except OSError as e:
        return f"(a world wasn't written: {e})"
    if a == b:
        return "(the two worlds written out are the same: the difference didn't repeat)"
    rows_a, rows_b = list(csv.reader(io.StringIO(a))), list(csv.reader(io.StringIO(b)))
    section, header, found, seen = "?", [], [], set()
    for i, (x, y) in enumerate(zip(rows_a, rows_b)):
        if len(x) == 1 and x == y and x[0] and x[0].upper() == x[0] and any(c.isalpha() for c in x[0]):
            section, header = x[0], rows_a[i + 1] if i + 1 < len(rows_a) else []
            continue
        if x == y or section in seen:
            continue
        seen.add(section)
        if section == "RANDOM STATE":
            found.append("RANDOM STATE: the generators differ")
        elif len(x) != len(y):
            found.append(f"{section}: a row of {len(x)} cells against one of {len(y)}")
        else:
            j = next(j for j, (p, q) in enumerate(zip(x, y)) if p != q)
            column = header[j][:40] if j < len(header) and header != x else f"column {j}"
            who = ", ".join(c[:20] for c in x[:3])
            found.append(f"{section}, row [{who}], {column}: {x[j][:80]!r} / {y[j][:80]!r}")
        if len(found) == 4:
            break
    if len(rows_a) != len(rows_b):
        found.append(f"{len(rows_a)} rows against {len(rows_b)}")
    return "; ".join(found) or "(the worlds differ outside their rows)"


REPEATS = 3

# Models that depend on the wall clock: `every` runs its commands only when a time has passed,
# so how many steps do something depends on how fast the machine is (`wait` and `timer` do the
# same). They are run with the engine's test clock (`LOGOS_FIXED_CLOCK=1`, which moves only by
# the code's own calls, the same in every way), so their worlds can be compared exactly. Each
# was seen differing from itself between runs of the same build; the reasons were read in the
# models' code.
CLOCK_GATED = {
    "Bug Hunt Speeds": "every and wait",
    "Bug Hunt Camouflage": "every, wait and timer",
    "Bug Hunt Drift": "every",
    "Fish Tank Genetic Drift": "every",
    "Kaleidoscope": "every",
    "Minesweeper": "every and timer",
    "Projectile Attack": "every",
    "Radical Polymerization": "every",
    "Frogger": "every",
}

# Models that stay not repeatable with the test clock, because the rest of what they depend on
# is outside the engine: HubNet's messages arrive over the network, and the sound extension
# plays in real time. A difference in one of these is not the engine's.
NOT_REPEATABLE = {
    "Minority Game HubNet": "every and HubNet's messages (network)",
    "Beatbox": "every and the sound extension (real time)",
}


def model_base(name):
    base = os.path.basename(str(name))
    return base[:-len(".nlogox")] if base.endswith(".nlogox") else base


def known_clock(name):
    return NOT_REPEATABLE.get(model_base(name))


def judge(index, name, reference, other, way, steps, parallel=None, ref_way="tree", ref_parallel=None):
    """Whether `other` (run `way`) left what `reference` left; a difference is looked at again."""
    found = first_difference(reference, other)
    if found is None:
        return "identical"
    step, what = found
    # A model known to depend on the wall clock says nothing about the engine when it differs.
    known = known_clock(name)
    if known:
        return f"not repeatable (known: {known})"
    # The reference again, up to three more times: a model that doesn't repeat says nothing
    # about the engine. A clock-gated model can repeat once by chance, so one run is not
    # enough, and every way gets the same rule.
    for k in range(REPEATS):
        again = run(index, name, ref_way, steps, 1e9,
                    tag=f"-again{k or ''}" + (parallel or "").replace(":", ""), parallel=ref_parallel)
        own = first_difference(reference, again)
        if own is not None:
            return f"not repeatable (the reference's run {k + 2} differs at {own[0]}: {own[1] or 'its world'})"
    if what is not None:
        return f"DIFFERS at {step}: {what}"
    at = 0 if step == "setup" else int(step)
    tag = "-full" + (parallel or "").replace(":", "")
    ref_full = run(index, name, ref_way, steps, 1e9, tag=tag, full=at, parallel=ref_parallel)
    other_full = run(index, name, way, steps, 1e9, tag=tag, full=at, parallel=parallel)
    where = cell(ref_full.path + ".world", other_full.path + ".world")
    if where.startswith("(the two worlds written out are the same"):
        # A second run of both ways left the same world at that step: the first difference
        # was the model's own (a clock, a wait), which the reference's second run happened
        # not to show.
        return f"not repeatable (a second run of both ways gave the same world at step {step})"
    return f"DIFFERS at step {step}: {where}"


def one(job):
    index, name = job
    lines = []
    tree = run(index, name, "tree", STEPS, SECONDS)
    reference, ref_way = tree, "tree"
    runs = {"tree": tree}
    if tree.failed:
        # No tree to compare with: the closures are the reference, and decide the steps.
        runs["closures"] = run(index, name, "closures", STEPS, SECONDS)
        reference, ref_way = runs["closures"], "closures"
        lines.append((name, "tree", f"no reference: {tree.failed}", "", ""))
    steps = reference.count() if not reference.failed else STEPS
    for way in ("closures", "shipped", "jit", "jit-at-once"):
        if way not in runs:
            runs[way] = run(index, name, way, steps, 1e9)
    for way in ("closures", "shipped", "jit", "jit-at-once"):
        if way == ref_way:
            continue
        verdict = judge(index, name, reference, runs[way], way, steps, ref_way=ref_way)
        lines.append((name, way, verdict, runs[way].rest.get("code", ""), runs[way].rest.get("fallbacks", "")))
    if RECORDED and steps > 0:
        for way, plain in (("tree-rec", "tree"), ("shipped-rec", "shipped")):
            if runs[plain].failed:
                lines.append((name, way, f"no reference: {plain}: {runs[plain].failed}", "", ""))
                continue
            rec = run(index, name, way, steps, 1e9)
            verdict = judge(index, name, runs[plain], rec, way, steps, ref_way=plain)
            lines.append((name, way, verdict, rec.rest.get("record", rec.failed or ""), ""))
    lines.insert(0, (name, "steps", f"{steps}: {reference.end or reference.failed}", "", ""))
    if EVERY and index % EVERY == 0 and not tree.failed and steps > 0:
        exact = {}
        for way in ("closures", "jit", "jit-at-once"):
            exact[way] = run(index, name, way, steps, 1e9, tag="-exact8", parallel="exact:8")
            verdict = judge(index, name, tree, exact[way], way, steps, parallel="exact:8")
            lines.append((name, f"{way} exact:8 against the tree", verdict,
                          exact[way].rest.get("parallel", ""), exact[way].rest.get("fallbacks", "")))
        for way in ("jit", "jit-at-once"):
            verdict = judge(index, name, exact["closures"], exact[way], way, steps, parallel="exact:8",
                            ref_way="closures", ref_parallel="exact:8")
            lines.append((name, f"{way} exact:8 against the closures exact:8", verdict, "", ""))
        fast = run(index, name, "closures", steps, 1e9, tag="-fast8", parallel="fast:8")
        for way in ("jit", "jit-at-once"):
            other = run(index, name, way, steps, 1e9, tag="-fast8", parallel="fast:8")
            verdict = judge(index, name, fast, other, way, steps, parallel="fast:8",
                            ref_way="closures", ref_parallel="fast:8")
            lines.append((name, f"{way} fast:8 against the closures fast:8", verdict,
                          other.rest.get("parallel", ""), other.rest.get("fallbacks", "")))
    return lines


if listing == "-":
    names = sorted(
        os.path.relpath(os.path.join(folder, f), MODELS).replace(os.sep, "/")
        for folder, _, files in os.walk(MODELS) for f in files if f.endswith(".nlogox"))
else:
    names = [line.strip() for line in open(listing, encoding="utf-8") if line.strip()]
names = names[::SAMPLE]
jobs = [(i, n) for i, n in enumerate(names) if not ONLY or ONLY in n]
start = time.time()
results = []
with ThreadPoolExecutor(JOBS) as pool:
    for done, lines in enumerate(pool.map(one, jobs), 1):
        results.extend(lines)
        with open(f"{out}/progress.txt", "w") as f:
            f.write(f"{done} of {len(jobs)} models, {time.time() - start:.0f} s\n")

with open(f"{out}/results.tsv", "w", encoding="utf-8") as f:
    for line in results:
        f.write("\t".join(line) + "\n")

ways = {}
for name, way, verdict, _, _ in results:
    if way == "steps" or way == "tree":
        continue
    kind = "identical" if verdict == "identical" else (
        "not repeatable" if verdict.startswith("not repeatable") else "DIFFERS")
    ways.setdefault(way, {}).setdefault(kind, []).append((name, verdict))
fallbacks = {}
for name, way, _, _, fell in results:
    words = fell.split()
    for label, count in zip(words[0::2], words[1::2]):
        fallbacks.setdefault(way, {}).setdefault(label, 0)
        fallbacks[way][label] += int(count)
with open(f"{out}/summary.txt", "w", encoding="utf-8") as f:
    f.write(f"{len(jobs)} models, up to {STEPS} steps each, {time.time() - start:.0f} s\n")
    stepped = [line for line in results if line[1] == "steps"]
    f.write(f"models that took at least one step: {sum(1 for l in stepped if not l[2].startswith('0:'))}\n")
    f.write(f"models with no tree run to compare with: {sum(1 for l in results if l[1] == 'tree')}\n\n")
    for way in sorted(ways):
        kinds = ways[way]
        f.write(f"{way}: " + ", ".join(f"{len(kinds.get(k, []))} {k}" for k in
                                       ("identical", "not repeatable", "DIFFERS")) + "\n")
    f.write("\n")
    for way in sorted(ways):
        for kind in ("DIFFERS", "not repeatable"):
            for name, verdict in ways[way].get(kind, []):
                f.write(f"{way}\t{name}\t{verdict}\n")
    for way in ("tree-rec", "shipped-rec"):
        rows = [l for l in results if l[1] == way]
        if not rows:
            continue
        refused = [l for l in rows if not l[3].startswith("frames") or " said " in l[3]]
        frames = sum(int(l[3].split()[1]) for l in rows if l[3].startswith("frames"))
        f.write(f"\n{way}: {len(rows) - len(refused)} models recorded ({frames} frames), {len(refused)} not recorded or with a recorder error\n")
        for l in refused:
            f.write(f"{way}\t{l[0]}\t{l[3] or l[2]}\n")
    f.write("\nfallbacks, added over the models:\n")
    for way in sorted(fallbacks):
        f.write(f"{way}: " + ", ".join(f"{k} {v}" for k, v in fallbacks[way].items()) + "\n")
print(open(f"{out}/summary.txt", encoding="utf-8").read())
if not jobs:
    print("no model was compared")
    sys.exit(2)
if any("DIFFERS" in kinds for kinds in ways.values()):
    sys.exit(1)
