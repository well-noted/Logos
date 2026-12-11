"""Run the model's BehaviorSpace experiments headless, one at a time, into the run records.

    python tools/run_claims.py [experiment ...]        (default: all of them, skipping tables already there)
    python tools/run_claims.py --no-suppression        the H12 determinism sets on the build without suppression
"""
import os
import pathlib
import re
import subprocess
import sys
import time

here = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(here / "tools"))
import nlrun  # noqa: E402
from build_model import DET, R14, SETS  # noqa: E402

RUNS = here.parents[1] / "research" / "heatwave-fires" / "runs"
MODEL = here / "heatwave-fires.nlogox"


def run(model, name, out):
    t = time.time()
    r = nlrun.run(str(model), name, str(out), timeout=6 * 3600)
    print(f"{name}: exit {r.returncode}, {time.time() - t:.0f} s", flush=True)
    if r.returncode != 0:
        print(r.stdout[-2000:], r.stderr[-2000:], flush=True)


def scrub(table, folder):
    """The table records each setting, and the internal-data-folder setting is a local path: replace it, and the
    throwaway model's path, so the committed table names no local path."""
    t = table.read_text(encoding="utf-8")
    t = t.replace(folder, "<internal-data-folder>").replace(folder.replace("/", "\\"), "<internal-data-folder>")
    t = re.sub(r'"[^"\n]*heatwave-fires-r14\.tmp\.nlogox"', '"heatwave-fires.nlogox"', t)
    table.write_text(t, encoding="utf-8", newline="")


def main():
    RUNS.mkdir(parents=True, exist_ok=True)
    if "--2014b" in sys.argv:
        # The rerun with the 2014b pre-fire grid. The grid is internal-use data kept outside the repository:
        # HEATWAVE_INTERNAL_DATA names the folder that holds <place>/fuels-2014b.asc. The model is built into a
        # throwaway copy beside it (so its data/ paths resolve) with that folder as the setting's value, and the
        # copy is removed afterwards; no local path is committed.
        folder = os.environ["HEATWAVE_INTERNAL_DATA"]
        variant = here / "heatwave-fires-r14.tmp.nlogox"
        subprocess.run([sys.executable, str(here / "tools" / "build_model.py"), "--out", str(variant)],
                       check=True, env=dict(os.environ, HEATWAVE_INTERNAL_DATA=folder))
        try:
            names = [a for a in sys.argv[1:] if not a.startswith("--")] or list(R14) + ["determinism-r14-h5b-lytton"]
            for n in names:
                out = RUNS / f"{n}.csv"
                if not out.exists():
                    run(variant, n, out)
                    scrub(out, folder)
            if "determinism-r14-h5b-lytton" in names:
                out = RUNS / "determinism-r14-h5b-lytton-again.csv"
                if not out.exists():
                    run(variant, "determinism-r14-h5b-lytton", out)
                    scrub(out, folder)
        finally:
            variant.unlink()
        return
    if "--no-suppression" in sys.argv:
        # beside the model, so its data/ paths resolve; removed afterwards
        variant = here / "heatwave-fires-nosupp.tmp.nlogox"
        subprocess.run([sys.executable, str(here / "tools" / "build_model.py"), "--no-suppression", str(variant)], check=True)
        try:
            for n in DET:
                run(variant, f"determinism-{n}", RUNS / f"nosupp-determinism-{n}.csv")
        finally:
            variant.unlink()
        return
    names = sys.argv[1:] or (list(SETS) + [f"determinism-{n}" for n in DET])
    for n in names:
        out = RUNS / f"{n}.csv"
        if out.exists():
            continue
        run(MODEL, n, out)
    # determinism: each set run twice
    for n in DET:
        out = RUNS / f"determinism-{n}-again.csv"
        if not out.exists() and not sys.argv[1:]:
            run(MODEL, f"determinism-{n}", out)


if __name__ == "__main__":
    main()
