"""Compare two BehaviorSpace tables of the same experiment, one from NetLogo and one from Logos's
native engine: every metric of every run must be the same number (to the digits each prints).

    python tools/same_numbers.py NETLOGO.csv NATIVE.csv [--steps N] [--early-stop] [--netlogo-log FILE] [--native-log FILE]

Runs are matched by their run number. Prints the number of runs and metrics compared and the first
differences; exits 1 if there is any.

A table is only as good as its run, and NetLogo 7.0.4 headless hides a runtime error in a run (exit
code 0, no message, a row still written; see nlrun.py). So before comparing, each run of each table
is checked: an experiment that records every step must have a row for every step, 0 to the last, and
with a "ticks" metric (go ticking once a step), ticks must equal the step on every row. --steps N
also demands that the last step is N, unless --early-stop says the model may end a run itself.
--netlogo-log and --native-log name files holding what each side printed; an error line in one (a
"NETLOGO ERROR" line from nlrun.py's wrappers, or Logos's "N error(s)" line) makes every run of that
side an errored run.

A run that is bad on both sides is NOT COMPARED, never a match: two engines that fail the same way
have the same numbers, which says nothing about the model. A run that is bad on one side only is a
difference. Exit status is 1 if any run is not clean, not compared or differs.
"""
import csv
import re
import sys

LOG_ERROR = re.compile(r"NETLOGO ERROR|\b[1-9]\d* error\(s\)|with runtime errors")


def load(path):
    with open(path, encoding="utf-8", newline="") as f:
        rows = list(csv.reader(f))
    h = next(i for i, r in enumerate(rows) if r and r[0] == "[run number]")
    hdr = rows[h]
    out = {}
    for r in rows[h + 1:]:
        if r and r[0].isdigit():
            out.setdefault(int(r[0]), []).append(dict(zip(hdr, r)))
    return hdr, out


def num(x):
    try:
        return float(x)
    except ValueError:
        return x


def log_errors(path):
    """The error lines of what one side printed (none when there is no log)."""
    if not path:
        return []
    with open(path, encoding="utf-8", errors="replace") as f:
        return [line.strip() for line in f if LOG_ERROR.search(line)]


def run_problems(rows, steps=None, early_stop=False):
    """What is wrong with one run's rows: a missing step, ticks behind the step, a short run."""
    problems = []
    got = [num(r["[step]"]) for r in rows]
    if len(rows) > 1 and got != list(range(len(rows))):
        problems.append(f"{len(rows)} rows whose steps are not 0 to {len(rows) - 1}")
    last = got[-1]
    if steps is not None and last != steps and not (early_stop and last < steps):
        problems.append(f"the last step is {last:g}, not {steps}")
    if "ticks" in rows[0]:
        late = next((r["[step]"] for r in rows if num(r["ticks"]) != num(r["[step]"])), None)
        if late is not None:
            problems.append(f"ticks fell behind the step at step {late}: a step stopped partway")
    return problems


def side_problems(runs, steps, early_stop, errors):
    """{run number: [problems]} for one table; the side's logged errors count against every run."""
    out = {}
    for run, rows in runs.items():
        out[run] = [f"logged error: {e}" for e in errors[:1]] + run_problems(rows, steps, early_stop)
    return out


def option(args, name):
    if name in args:
        i = args.index(name)
        value = args[i + 1]
        del args[i:i + 2]
        return value
    return None


def main():
    args = sys.argv[1:]
    steps = option(args, "--steps")
    steps = int(steps) if steps is not None else None
    log_a, log_b = option(args, "--netlogo-log"), option(args, "--native-log")
    early_stop = "--early-stop" in args
    if early_stop:
        args.remove("--early-stop")
    ha, a = load(args[0])
    hb, b = load(args[1])
    cols = [c for c in ha if c in hb and c not in ("[run number]", "[step]")]
    if sorted(a) != sorted(b):
        print("different run numbers:", len(a), len(b))
        sys.exit(1)
    pa = side_problems(a, steps, early_stop, log_errors(log_a))
    pb = side_problems(b, steps, early_stop, log_errors(log_b))
    bad = []
    not_compared = []
    unhealthy = []
    n = 0
    for run in sorted(a):
        if pa[run] and pb[run]:
            not_compared.append(run)
            continue
        if pa[run] or pb[run]:
            unhealthy.append(run)
            continue
        if len(a[run]) != len(b[run]):
            unhealthy.append(run)
            pa[run].append(f"{len(a[run])} rows against {len(b[run])} on the other side")
            continue
        ra, rb = a[run][-1], b[run][-1]
        for c in cols:
            n += 1
            if num(ra[c]) != num(rb[c]):
                bad.append((run, c, ra[c], rb[c]))
    print(f"{len(a)} runs, {len(cols)} columns, {n} values compared; {len(bad)} differ")
    for x in bad[:10]:
        print("  run", x[0], x[1], "NetLogo", x[2], "native", x[3])
    for run in unhealthy:
        print(f"  run {run}: DIFFERS, one side is not a clean run")
        print("    NetLogo errors:", pa[run] or "none")
        print("    native errors:", pb[run] or "none")
    for run in not_compared:
        print(f"  run {run}: NOT COMPARED, both sides errored")
        print("    NetLogo errors:", pa[run])
        print("    native errors:", pb[run])
    if not_compared:
        print(f"{len(not_compared)} run(s) NOT COMPARED: identical failures are not a match")
    sys.exit(1 if bad or unhealthy or not_compared else 0)


main()
