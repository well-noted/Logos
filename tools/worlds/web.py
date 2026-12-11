#!/usr/bin/env python3
"""Checks that a model exported as a web page gives the desktop's numbers: the engine the page
carries (the `logos-web` crate built for wasm32, run under Node by web.mjs) must leave the same
world as the native engine (the `worlds` tool, the closures, as compare.py runs them), bit for
bit, after setup and after every go step, and print the same, for the same model and seed.
compare.py checks that the closures leave the same worlds as the tree and machine code.

  python3 tools/worlds/web.py OUT EXE WASM MODELS [--every K] [--steps N] [--seconds S]
                              [--jobs J] [--only TEXT] [--timeout T] [--models-dir DIR]
                              [--font FILE] [--cli LOGOS [--template DIR]]

EXE is the `worlds` example of logos-native-bridge; WASM is logos_web.wasm. MODELS is a file
that names the models, one a line, as paths under the models folder (or as absolute paths), or
`-` for every .nlogox file under it; --every K takes each Kth of them. The models folder is
--models-dir, else `models` under LOGOS_NETLOGO_HOME, else the default install under ~/opt. --font is the label
font both sides draw with (labels stamped into the drawing are in the world), by default the
first of the `worlds` tool's own Linux fonts that exists. OUT gets:

  results.tsv   a line for each model: identical, or the first difference
  summary.txt   the counts and every model that isn't identical
  runs/         each side's record (N-native.txt, N-web.txt)

With --cli (the `logos` program), each model is first exported as a page (`logos export-page
MODEL --walkthroughs`, with --template for the page template), and the page's engine runs the
model text and the data files the page carries (web.mjs --page), so a model that reads its data
files is compared too, and the exporter is checked with the engine. The pages are kept in
OUT/pages/. Without it the models run as files, and one that reads files is listed, not compared.

A model the page can't run is reported as such, not as a difference: one that uses an
extension or HubNet a page doesn't have (NOT_IN_A_PAGE, as `logos-web` lists them), asks the
user questions (`user-input` and the rest) or reads files, which a page can't yet; one whose
procedures recurse deeper than a browser's call stack allows ("too deep for a page": the page
stops with a message, it gives no other numbers); or one the native run couldn't open or set
up. NetLogo's primitive table comes from the bridge jar as compare.py makes it, into
OUT/table.json, so the native run opens the models that use extensions. The page runs go for as many steps as the native run
made (which stops after --seconds of steps), so the two make the same steps.

It ends with 1 when any world differs, and with 2 when no model was compared.
"""
import json
import os
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

args = sys.argv[1:]


def opt(name, default):
    if name in args:
        return args[args.index(name) + 1]
    return default


out, exe, wasm, listing = args[0], args[1], args[2], args[3]
STEPS = int(opt("--steps", 100))
SECONDS = float(opt("--seconds", 10))
JOBS = int(opt("--jobs", 4))
SAMPLE = int(opt("--every", 1))
ONLY = opt("--only", None)
TIMEOUT = float(opt("--timeout", 300))
MODELS = opt("--models-dir", None)
if MODELS is None:
    home = os.environ.get("LOGOS_NETLOGO_HOME", "")
    MODELS = os.path.join(home, "models") if home and os.path.isdir(os.path.join(home, "models")) \
        else os.path.expanduser("~/opt/NetLogo 7.0.4/models")
FONTS = [
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
]
FONT = opt("--font", None) or next((f for f in FONTS if os.path.exists(f)), None)
HERE = os.path.dirname(os.path.abspath(__file__))
CLI = opt("--cli", None)
TEMPLATE = opt("--template", None)

# The extensions a page lacks (crates/logos-web/src/page.rs, NOT_IN_A_PAGE).
NOT_IN_A_PAGE = {"arduino", "fetch", "gis", "gogo", "llm", "ls", "py", "sound", "sr", "vid"}

os.makedirs(f"{out}/runs", exist_ok=True)
env = dict(os.environ)
for name in list(env):
    if name.startswith("LOGOS_JIT") or name == "LOGOS_NATIVE_CLOSURES":
        del env[name]
env.update({"LOGOS_NATIVE_CLOSURES": "1", "LOGOS_JIT": "0", "LOGOS_HUBNET_ADDRESS": "127.0.0.1"})
# The jar and NetLogo of the default install under ~/opt, where the caller names none (as compare.py).
env.setdefault("LOGOS_BRIDGE_JAR", os.path.expanduser("~/opt/logos-bridge/logos-bridge-0.0.0.jar"))
env.setdefault("LOGOS_NETLOGO_HOME", os.path.expanduser("~/opt/netlogo-7.0.4-windows-layout"))
TABLE = f"{out}/table.json"
if not os.path.exists(TABLE):
    made = subprocess.run([exe, "--table-to", TABLE], env=env, capture_output=True, text=True)
    if made.returncode != 0 or not os.path.exists(TABLE):
        print("no primitive table:", made.stderr.strip()[:300])
        TABLE = None
if FONT:
    env["LOGOS_LABEL_FONT"] = FONT


def model_paths():
    if listing == "-":
        found = []
        for root, _, files in os.walk(MODELS):
            found += [os.path.relpath(os.path.join(root, f), MODELS) for f in files if f.endswith(".nlogox")]
        names = sorted(found)
    else:
        names = [l.strip() for l in open(listing, encoding="utf-8") if l.strip() and not l.startswith("#")]
    names = names[::SAMPLE]
    if ONLY:
        names = [n for n in names if ONLY.lower() in n.lower()]
    return names


def full_path(name):
    return name if os.path.isabs(name) else os.path.join(MODELS, name)


def not_in_page(path, files_in_page=False):
    """Why a page can't run the model, or None: an extension or HubNet it lacks."""
    try:
        text = open(path, encoding="utf-8", errors="replace").read()
    except OSError as e:
        return f"unreadable: {e}"
    # The code only, not the Info text, which may name primitives it doesn't run.
    code = re.search(r"<code><!\[CDATA\[(.*?)\]\]></code>", text, re.S)
    text = code.group(1) if code else text
    used = set()
    for block in re.findall(r"extensions\s*\[([^\]]*)\]", text, re.I):
        used |= {w.lower() for w in block.split()}
    lacking = sorted(used & NOT_IN_A_PAGE)
    if lacking:
        return "extensions " + " ".join(lacking)
    if re.search(r"\bhubnet-", text, re.I):
        return "HubNet"
    # With the page's files in it (--cli), a `user-message` is a model's report that a data file is
    # missing (Alaska, Elephants): the run says if it is reached, which it is not with the data.
    asks = "input|one-of|yes-or-no|file|new-file|directory" if files_in_page else "input|one-of|yes-or-no|message|file|new-file|directory"
    if re.search(r"\buser-(" + asks + r")\b", text, re.I):
        return "asks the user questions"
    if not files_in_page and re.search(r"\b(file-open|import-world|import-pcolors|import-pcolors-rgb|import-drawing|import-a:[\w-]+|csv:from-file)\b", text, re.I):
        return "reads files"
    return None


def record(path):
    steps, end, rest = [], None, {}
    if not os.path.exists(path):
        return None
    for line in open(path, encoding="utf-8", errors="replace"):
        word, _, text = line.rstrip("\n").partition(" ")
        if word == "setup" or word.isdigit():
            steps.append((word, text))
        elif word == "end":
            end = text
        else:
            rest[word] = text
    return {"steps": steps, "end": end, "rest": rest}


def compare(index, name):
    path = full_path(name)
    why = not_in_page(path, files_in_page=bool(CLI))
    if why:
        return name, "not in a page", why
    native_out = f"{out}/runs/{index}-native.txt"
    web_out = f"{out}/runs/{index}-web.txt"
    for stale in (native_out, web_out):
        if os.path.exists(stale):
            os.remove(stale)
    cmd = [exe, "--one", path, "--name", name, "--out", native_out, "--steps", str(STEPS), "--seconds", str(SECONDS)]
    if TABLE:
        cmd += ["--table", TABLE]
    try:
        ran = subprocess.run(cmd, env=env, capture_output=True, text=True, timeout=TIMEOUT)
    except subprocess.TimeoutExpired:
        return name, "native failed", f"no end within {TIMEOUT:.0f} s"
    native = record(native_out)
    if ran.returncode != 0 or native is None:
        return name, "native failed", (ran.stderr.strip().splitlines() or ["?"])[-1][:200]
    if (native["end"] or "").startswith(("not opened", "setup failed", "no go button")):
        return name, "native didn't run", native["end"]
    made = sum(1 for w, _ in native["steps"] if w != "setup")
    pressed = native["rest"].get("pressed", "{}")
    if json.loads(pressed).get("clockDriven"):
        return name, "not in a page", "go reads the wall clock (not repeatable)"
    cmd = ["node", f"{HERE}/web.mjs", wasm, path, web_out, "--pressed", pressed, "--steps", str(made)]
    if CLI:
        os.makedirs(f"{out}/pages", exist_ok=True)
        page = f"{out}/pages/{index}.html"
        export = [CLI, "export-page", path, "--walkthroughs", "--out", page]
        if TEMPLATE:
            export += ["--template", TEMPLATE]
        made_page = subprocess.run(export, env=env, capture_output=True, text=True, timeout=TIMEOUT)
        if made_page.returncode != 0 or not os.path.exists(page):
            return name, "export failed", (made_page.stderr.strip().splitlines() or ["?"])[-1][:200]
        cmd += ["--page", page]
    if FONT:
        cmd += ["--font", FONT]
    try:
        ran = subprocess.run(cmd, capture_output=True, text=True, timeout=TIMEOUT)
    except subprocess.TimeoutExpired:
        return name, "web failed", f"no end within {TIMEOUT:.0f} s"
    web = record(web_out)
    if ran.returncode != 0 and "Maximum call stack size exceeded" in ran.stderr:
        return name, "too deep for a page", "a procedure recursed deeper than a browser's call stack"
    if ran.returncode != 0 or web is None:
        return name, "web failed", (ran.stderr.strip().splitlines() or ["?"])[-1][:200]
    for (step, x), (other, y) in zip(native["steps"], web["steps"]):
        if step != other or x != y:
            a, b = x.split(), y.split()
            what = "drawing only" if a[1:] == b[1:] else "world"
            return name, "differs", f"step {step}: {what}"
    if len(native["steps"]) != len(web["steps"]):
        return name, "differs", f"steps {len(native['steps'])} / {len(web['steps'])}: {web['end']}"
    native_end = native["end"]
    if native_end and native_end.startswith("time after"):
        native_end = f"limit after {made} steps"
    if native_end != web["end"]:
        return name, "differs", f"end {native['end']} / {web['end']}"
    if native["rest"].get("printed") != web["rest"].get("printed"):
        return name, "differs", "the text printed differs"
    return name, "identical", f"{made} steps"


def main():
    names = model_paths()
    with ThreadPoolExecutor(JOBS) as pool:
        results = list(pool.map(lambda p: compare(*p), enumerate(names)))
    with open(f"{out}/results.tsv", "w", encoding="utf-8") as f:
        for name, verdict, detail in results:
            f.write(f"{name}\t{verdict}\t{detail}\n")
    counts = {}
    for _, verdict, _ in results:
        counts[verdict] = counts.get(verdict, 0) + 1
    lines = [f"{len(results)} models: " + ", ".join(f"{n} {v}" for v, n in sorted(counts.items()))]
    lines += [f"{v}\t{n}\t{d}" for n, v, d in results if v != "identical"]
    open(f"{out}/summary.txt", "w", encoding="utf-8").write("\n".join(lines) + "\n")
    print("\n".join(lines))
    if counts.get("differs") or counts.get("web failed") or counts.get("export failed"):
        return 1
    return 0 if counts.get("identical") else 2


sys.exit(main())
