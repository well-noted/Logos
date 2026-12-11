"""Claim H10: the same numbers on Logos's native engine as in NetLogo 7.0.4, bit for bit.

    python tools/native_check.py LOGOS-EXE OUT-DIR

For each determinism set (h5b-lytton, h7-2021, h8-1941-then-2021), it runs the model's experiment
`determinism-<set>` on the native engine (`LOGOS-EXE run determinism-<set> examples/heatwave-fires
--engine native --workers 1 --out OUT-DIR/<set>`) and compares its table.csv with NetLogo's table
in the run records by tools/same_numbers.py: every metric of every run, including
rng-probe and grid-digest, must be the same number. Exits 1 on any difference.

Risks, from the spec's section 6:
`exp` and `ln` must be fdlibm's (the engine's strict module), powers are written as exp(y ln x),
and the model reads its data with the csv extension (csv:from-file), which the native engine must
support or run through NetLogo.
"""
import pathlib
import subprocess
import sys

here = pathlib.Path(__file__).resolve().parents[1]
RUNS = here.parents[1] / "research" / "heatwave-fires" / "runs"
SETS = ["h5b-lytton", "h7-2021", "h8-1941-then-2021"]


def main():
    exe, out = sys.argv[1], pathlib.Path(sys.argv[2])
    bad = 0
    for s in SETS:
        d = out / s
        r = subprocess.run([exe, "run", f"determinism-{s}", str(here), "--engine", "native", "--workers", "1", "--out", str(d)])
        if r.returncode != 0:
            print(s, "native run failed")
            bad += 1
            continue
        c = subprocess.run([sys.executable, str(here / "tools" / "same_numbers.py"), str(RUNS / f"determinism-{s}.csv"),
                            str(d / "table.csv")])
        bad += c.returncode != 0
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
