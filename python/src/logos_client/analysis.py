"""Helpers that turn an experiment design and its results into SALib's inputs.

Logos generates the parameter sample (Latin hypercube, Saltelli's Sobol scheme, or Morris
trajectories) in Rust and stores the ranges and table in `<model>.experiments.toml`.
Statistics and sensitivity indices are computed in Python with SALib (`pip install SALib`).
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Any


def salib_problem(design_or_ranges: Mapping[str, Any] | Sequence[Mapping[str, Any]]) -> dict[str, Any]:
    """Builds a SALib `problem` dictionary (`num_vars`, `names`, `bounds`) from a Logos
    design dictionary or its `ranges` list."""
    ranges: Sequence[Mapping[str, Any]]
    if isinstance(design_or_ranges, Mapping):
        ranges = design_or_ranges.get("ranges", [])
    else:
        ranges = design_or_ranges
    names = [str(r["name"]) for r in ranges]
    bounds = [[float(r["min"]), float(r["max"])] for r in ranges]
    return {
        "num_vars": len(names),
        "names": names,
        "bounds": bounds,
    }


def _final_run_values(results: Any, metric: str) -> list[float]:
    """Extracts one numeric value per run (the final step of each run, in run-number order)
    from a pandas DataFrame, pyarrow Table, or sequence of row mappings."""
    return _final_runs(results, metric, [])[0]


def _number(v: Any) -> float | None:
    try:
        return float(v)
    except (TypeError, ValueError):
        return None


def _final_runs(
    results: Any, metric: str, names: Sequence[str]
) -> tuple[list[float], list[list[float | None]] | None]:
    """Each run's final value of `metric`, in run-number order, and the run's values of the
    variables `names` from the same row (None when the results don't have them all)."""
    rows: list[dict[str, Any]]
    if hasattr(results, "to_dict") and hasattr(results, "columns"):
        # pandas DataFrame
        rows = results.to_dict(orient="records")
    elif hasattr(results, "to_pylist"):
        # pyarrow Table
        rows = results.to_pylist()
    elif isinstance(results, Sequence):
        rows = [dict(r) for r in results]
    else:
        raise TypeError("results must be a pandas DataFrame, pyarrow Table, or sequence of dicts")

    by_run: dict[int, tuple[int, float, list[float | None]]] = {}
    have_names = bool(names) and bool(rows) and all(n in rows[0] for n in names)
    for r in rows:
        run_num = int(r.get("[run number]", r.get("run", 0)))
        step = int(r.get("[step]", r.get("step", 0)))
        val = r.get(metric)
        if run_num <= 0 or val is None:
            continue
        fval = float(val)
        prev = by_run.get(run_num)
        if prev is None or step >= prev[0]:
            xs = [_number(r.get(n)) for n in names] if have_names else []
            by_run[run_num] = (step, fval, xs)

    order = sorted(by_run)
    values = [by_run[k][1] for k in order]
    return values, ([by_run[k][2] for k in order] if have_names else None)


def _row_groups(
    n_rows: int,
    n_runs: int,
    repetitions: int,
    sequential: bool,
    run_x: list[list[float | None]] | None,
    x_rows: list[list[float]],
    bounds: Sequence[Sequence[float]],
    names: Sequence[str] = (),
) -> list[list[int]]:
    """Which runs (indices in run-number order) ran each design row.

    A design's runs are its rows, each crossed with the values of the experiment's variables
    the design doesn't set (a `random-seed` variable, say), and repeated. With sequential run
    order a row's runs come together; otherwise the whole set of rows comes once per
    repetition, each row's crossed runs together. When the results carry each run's values of
    the design's variables, the grouping is the one those values agree with, so it doesn't
    depend on knowing the repetitions and the order; else it follows `repetitions` and
    `sequential`."""
    per_row = n_runs // n_rows

    def contiguous() -> list[list[int]]:
        return [list(range(i * per_row, (i + 1) * per_row)) for i in range(n_rows)]

    def interleaved(crossed: int) -> list[list[int]]:
        reps = per_row // crossed
        return [
            [r * n_rows * crossed + i * crossed + c for r in range(reps) for c in range(crossed)]
            for i in range(n_rows)
        ]

    stated = contiguous() if sequential or repetitions <= 1 else (
        interleaved(per_row // repetitions) if per_row % repetitions == 0 else None
    )
    if run_x is None:
        if stated is None:
            raise ValueError(
                f"{n_runs} runs don't divide into {n_rows} design rows of {repetitions} repetitions"
            )
        return stated

    spans = [abs(float(b[1]) - float(b[0])) or 1.0 for b in bounds]

    def agrees(groups: list[list[int]]) -> bool:
        for i, runs in enumerate(groups):
            for j in runs:
                for k, x in enumerate(run_x[j]):
                    if x is None or abs(x - x_rows[i][k]) > 1e-9 * max(1.0, spans[k]) + 1e-12:
                        return False
        return True

    candidates: list[list[list[int]]] = [] if stated is None else [stated]
    candidates.append(contiguous())
    candidates.extend(interleaved(c) for c in range(1, per_row + 1) if per_row % c == 0)
    for groups in candidates:
        if agrees(groups):
            return groups
    raise ValueError(
        f"the {n_runs} runs don't match the design's {n_rows} rows: their values of "
        f"{', '.join(names)} differ from the design table. Are these "
        "the results of this design?"
    )


def salib_inputs(
    design: Mapping[str, Any],
    results: Any,
    metric: str | Sequence[float],
    *,
    repetitions: int = 1,
    sequential: bool = True,
) -> tuple[dict[str, Any], list[list[float]], list[float]]:
    """Turns a Logos `design` dictionary and experiment `results` into `(problem, X, Y)`
    for SALib.

    - `design`: the `[experiments.<name>.design]` dictionary (with `ranges` and `table`).
    - `results`: a `pandas.DataFrame`, `pyarrow.Table`, sequence of row dicts (in which case
      `metric` names the column to read), or a pre-extracted 1D sequence of float outputs
      (one per run).
    - When `repetitions > 1`, replicate runs of each design row are averaged so `len(Y) == len(X)`.
    """
    problem = salib_problem(design)
    raw_table = design.get("table", [])
    x_rows: list[list[float]] = [[float(v) for v in row] for row in raw_table]

    run_x: list[list[float | None]] | None = None
    if isinstance(metric, str):
        run_y, run_x = _final_runs(results, metric, problem["names"])
    else:
        run_y = [float(v) for v in metric]

    n_rows = len(x_rows)
    reps = max(1, int(repetitions))
    if len(run_y) == n_rows:
        y_rows = run_y
    elif n_rows > 0 and len(run_y) > n_rows and len(run_y) % n_rows == 0:
        # Each row's runs (its repetitions and the values of variables the design doesn't
        # set, such as random-seed), averaged.
        groups = _row_groups(
            n_rows, len(run_y), reps, sequential, run_x, x_rows, problem["bounds"], problem["names"]
        )
        y_rows = [sum(run_y[j] for j in g) / len(g) for g in groups]
    else:
        raise ValueError(
            f"expected {n_rows} run values, or a multiple of {n_rows} (repetitions, or variables "
            f"the design doesn't set), for a design table of {n_rows} rows; got {len(run_y)}"
        )

    return problem, x_rows, y_rows


def analyze_sobol(
    design: Mapping[str, Any],
    results: Any,
    metric: str | Sequence[float],
    *,
    repetitions: int = 1,
    sequential: bool = True,
) -> dict[str, Any]:
    """Computes first-order (`S1`) and total-order (`ST`) Sobol sensitivity indices for a
    Sobol design. Uses `SALib.analyze.sobol.analyze` when `SALib` and `numpy` are installed,
    and otherwise computes Saltelli's / Jansen's estimators directly (matching SALib's
    `sobol.analyze`)."""
    problem, x_rows, y_rows = salib_inputs(
        design, results, metric, repetitions=repetitions, sequential=sequential
    )
    second_order = bool(design.get("second_order", design.get("secondOrder", True)))
    try:
        import numpy as np  # type: ignore[import-not-found]
        from SALib.analyze import sobol  # type: ignore[import-not-found]

        si = sobol.analyze(
            problem,
            np.asarray(y_rows, dtype=float),
            calc_second_order=second_order,
        )
        return {
            "names": problem["names"],
            "S1": [float(v) for v in si["S1"]],
            "ST": [float(v) for v in si["ST"]],
            "problem": problem,
            "X": x_rows,
            "Y": y_rows,
        }
    except ImportError:
        return _sobol_indices_from_y(problem, x_rows, y_rows, second_order=second_order)


def analyze_morris(
    design: Mapping[str, Any],
    results: Any,
    metric: str | Sequence[float],
    *,
    repetitions: int = 1,
    sequential: bool = True,
) -> dict[str, Any]:
    """Computes Morris elementary-effects indices (`mu`, `mu_star`, `sigma`) for a Morris
    design. Uses `SALib.analyze.morris.analyze` when `SALib` and `numpy` are installed, and
    otherwise computes the trajectory elementary effects directly (matching SALib)."""
    problem, x_rows, y_rows = salib_inputs(
        design, results, metric, repetitions=repetitions, sequential=sequential
    )
    levels = int(design.get("levels", 4))
    try:
        import numpy as np  # type: ignore[import-not-found]
        from SALib.analyze import morris  # type: ignore[import-not-found]

        si = morris.analyze(
            problem,
            np.asarray(x_rows, dtype=float),
            np.asarray(y_rows, dtype=float),
            num_levels=levels,
        )
        return {
            "names": problem["names"],
            "mu": [float(v) for v in si["mu"]],
            "mu_star": [float(v) for v in si["mu_star"]],
            "sigma": [float(v) for v in si["sigma"]],
            "problem": problem,
            "X": x_rows,
            "Y": y_rows,
        }
    except ImportError:
        return _morris_indices_from_xy(problem, x_rows, y_rows, levels=levels)


def _sobol_indices_from_y(
    problem: dict[str, Any],
    x_rows: list[list[float]],
    y_rows: list[float],
    *,
    second_order: bool,
) -> dict[str, Any]:
    """Saltelli (2010) first-order and Jansen (1999) total-order Sobol estimators, matching
    `SALib.analyze.sobol.analyze`."""
    d = int(problem["num_vars"])
    step = 2 * d + 2 if second_order else d + 2
    if len(y_rows) == 0 or len(y_rows) % step != 0:
        raise ValueError(f"Sobol Y length {len(y_rows)} is not a multiple of {step}")
    n = len(y_rows) // step
    # Normalize Y to zero mean and unit variance, as SALib does (`Y = (Y - Y.mean()) / Y.std()`).
    mean_y = sum(y_rows) / len(y_rows)
    var_y = sum((y - mean_y) ** 2 for y in y_rows) / len(y_rows)
    if var_y == 0.0:
        return {"names": problem["names"], "S1": [0.0] * d, "ST": [0.0] * d, "problem": problem, "X": x_rows, "Y": y_rows}
    std_y = var_y ** 0.5
    yn = [(y - mean_y) / std_y for y in y_rows]

    a = [yn[i * step] for i in range(n)]
    b = [yn[i * step + step - 1] for i in range(n)]
    ab = [[yn[i * step + 1 + j] for i in range(n)] for j in range(d)]

    # Variance of [A, B] combined (ddof=1, matching SALib's `np.var(np.r_[A, B], ddof=1)`).
    ab_all = a + b
    mean_ab = sum(ab_all) / len(ab_all)
    var_ab = sum((v - mean_ab) ** 2 for v in ab_all) / (len(ab_all) - 1)

    s1: list[float] = []
    st: list[float] = []
    for j in range(d):
        # Saltelli 2010: mean(B * (AB_j - A)) / var(r_[A, B])
        num_s1 = sum(b[i] * (ab[j][i] - a[i]) for i in range(n)) / n
        s1.append(num_s1 / var_ab)
        # Jansen 1999: 0.5 * mean((A - AB_j)^2) / var(r_[A, B])
        num_st = 0.5 * sum((a[i] - ab[j][i]) ** 2 for i in range(n)) / n
        st.append(num_st / var_ab)

    return {
        "names": problem["names"],
        "S1": s1,
        "ST": st,
        "problem": problem,
        "X": x_rows,
        "Y": y_rows,
    }


def _morris_indices_from_xy(
    problem: dict[str, Any],
    x_rows: list[list[float]],
    y_rows: list[float],
    *,
    levels: int,
) -> dict[str, Any]:
    """Morris elementary effects per trajectory, matching `SALib.analyze.morris.analyze`."""
    d = int(problem["num_vars"])
    bounds: list[list[float]] = problem["bounds"]
    traj_len = d + 1
    if len(x_rows) == 0 or len(x_rows) % traj_len != 0 or len(y_rows) != len(x_rows):
        raise ValueError(f"Morris inputs must be a multiple of {traj_len} rows")
    n_traj = len(x_rows) // traj_len
    delta = levels / (2.0 * (levels - 1))
    effects: list[list[float]] = [[] for _ in range(d)]

    for t in range(n_traj):
        base = t * traj_len
        for s in range(d):
            x0 = x_rows[base + s]
            x1 = x_rows[base + s + 1]
            y0 = y_rows[base + s]
            y1 = y_rows[base + s + 1]
            for j in range(d):
                span = bounds[j][1] - bounds[j][0]
                u0 = (x0[j] - bounds[j][0]) / span
                u1 = (x1[j] - bounds[j][0]) / span
                du = u1 - u0
                if abs(du) > 1e-9:
                    ee = (y1 - y0) / (delta if du > 0 else -delta)
                    effects[j].append(ee)
                    break

    mu: list[float] = []
    mu_star: list[float] = []
    sigma: list[float] = []
    for j in range(d):
        ees = effects[j]
        m = sum(ees) / len(ees) if ees else 0.0
        ms = sum(abs(e) for e in ees) / len(ees) if ees else 0.0
        sig = (
            (sum((e - m) ** 2 for e in ees) / max(1, len(ees) - 1)) ** 0.5
            if len(ees) > 1
            else 0.0
        )
        mu.append(m)
        mu_star.append(ms)
        sigma.append(sig)

    return {
        "names": problem["names"],
        "mu": mu,
        "mu_star": mu_star,
        "sigma": sigma,
        "problem": problem,
        "X": x_rows,
        "Y": y_rows,
    }


def load_design(experiments_toml: str | Path, experiment: str) -> dict[str, Any]:
    """Reads `[experiments.<experiment>.design]` from `<model>.experiments.toml`."""
    text = Path(experiments_toml).read_text(encoding="utf-8")
    try:
        import tomllib  # type: ignore[import-not-found]

        doc = tomllib.loads(text)
        return dict(doc.get("experiments", {}).get(experiment, {}).get("design", {}))
    except ImportError:
        # Minimal fallback for Python 3.10 when tomllib isn't in stdlib
        import json as _json

        raise RuntimeError(
            "Python 3.11+ includes tomllib; on Python 3.10 pass the design dict directly"
        ) from None