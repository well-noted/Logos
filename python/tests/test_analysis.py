"""Sensitivity indices through SALib's helpers on the Ishigami function and Morris
trajectories."""

from __future__ import annotations

import math
from logos_client import analyze_morris, analyze_sobol, salib_inputs, salib_problem


def _sobol_unit_3d(n: int, second_order: bool = True) -> list[list[float]]:
    """Joe & Kuo direction numbers for dimensions 1..6, matching `crates/logos-experiment/src/design.rs`."""
    jk: list[tuple[int, int, list[int]]] = [
        (1, 0, [1]),
        (2, 1, [1, 3]),
        (3, 1, [1, 3, 1]),
        (3, 2, [1, 1, 1]),
        (4, 1, [1, 1, 3, 3]),
    ]
    dirs: list[list[int]] = []
    for dim in range(6):
        v = [0] * 32
        if dim == 0:
            for i in range(32):
                v[i] = 1 << (31 - i)
        else:
            s, a, m = jk[dim - 1]
            for i in range(s):
                v[i] = m[i] << (31 - i)
            for i in range(s, 32):
                nxt = v[i - s] ^ (v[i - s] >> s)
                for k in range(1, s):
                    if ((a >> (s - 1 - k)) & 1) != 0:
                        nxt ^= v[i - k]
                v[i] = nxt
        dirs.append(v)

    x = [0] * 6
    scale = 1.0 / float(1 << 32)
    base: list[list[float]] = []
    for i in range(n):
        if i > 0:
            # Rightmost zero bit of (i - 1)
            m_val = i - 1
            c = 0
            while (m_val & 1) == 1:
                m_val >>= 1
                c += 1
            for j in range(6):
                x[j] ^= dirs[j][c]
        base.append([xj * scale for xj in x])

    out: list[list[float]] = []
    for pt in base:
        a_pt = pt[:3]
        b_pt = pt[3:6]
        out.append(list(a_pt))
        for k in range(3):
            ab = list(a_pt)
            ab[k] = b_pt[k]
            out.append(ab)
        if second_order:
            for k in range(3):
                ba = list(b_pt)
                ba[k] = a_pt[k]
                out.append(ba)
        out.append(list(b_pt))
    return out


def ishigami(x1: float, x2: float, x3: float, a: float = 7.0, b: float = 0.1) -> float:
    return math.sin(x1) + a * (math.sin(x2) ** 2) + b * (x3 ** 4) * math.sin(x1)


def test_y2_sobol_ishigami_matches_analytical_indices() -> None:
    """For a Sobol design on a model computing the Ishigami function, the client's helper
    gives first-order and total-order indices matching the analytical values within SALib's
    tolerance."""
    n = 512
    unit = _sobol_unit_3d(n, second_order=True)
    lo, hi = -math.pi, math.pi
    table = [[lo + u * (hi - lo) for u in row] for row in unit]
    design = {
        "method": "sobol",
        "samples": n,
        "secondOrder": True,
        "ranges": [
            {"name": "x1", "min": lo, "max": hi},
            {"name": "x2", "min": lo, "max": hi},
            {"name": "x3", "min": lo, "max": hi},
        ],
        "table": table,
    }
    problem = salib_problem(design)
    assert problem["num_vars"] == 3
    assert problem["names"] == ["x1", "x2", "x3"]

    # Simulate BehaviorSpace results rows (one final step per run).
    results_rows = [
        {"[run number]": idx + 1, "[step]": 1, "ishigami": ishigami(r[0], r[1], r[2])}
        for idx, r in enumerate(table)
    ]
    res = analyze_sobol(design, results_rows, "ishigami")

    # Analytical Ishigami indices for a = 7.0, b = 0.1:
    a, b = 7.0, 0.1
    var = (a ** 2) / 8.0 + (b * (math.pi ** 4)) / 5.0 + ((b ** 2) * (math.pi ** 8)) / 18.0 + 0.5
    s1_exact = [
        0.5 * ((1.0 + b * (math.pi ** 4) / 5.0) ** 2) / var,
        ((a ** 2) / 8.0) / var,
        0.0,
    ]
    v13 = (8.0 * (b ** 2) * (math.pi ** 8) / 225.0) / var
    st_exact = [
        s1_exact[0] + v13,
        s1_exact[1],
        v13,
    ]

    for i in range(3):
        assert abs(res["S1"][i] - s1_exact[i]) < 0.05, f"S1[{i}]: {res['S1'][i]} vs {s1_exact[i]}"
        assert abs(res["ST"][i] - st_exact[i]) < 0.05, f"ST[{i}]: {res['ST'][i]} vs {st_exact[i]}"


def test_morris_helper_identifies_linear_effects() -> None:
    # Two-variable trajectory on 4 levels (delta = 2/3): y = 10*x1 - 2*x2
    design = {
        "method": "morris",
        "samples": 2,
        "levels": 4,
        "ranges": [
            {"name": "x1", "min": 0.0, "max": 1.0},
            {"name": "x2", "min": 0.0, "max": 1.0},
        ],
        "table": [
            [0.0, 0.0],
            [2.0 / 3.0, 0.0],
            [2.0 / 3.0, 2.0 / 3.0],
            [1.0 / 3.0, 1.0],
            [1.0 / 3.0, 1.0 / 3.0],
            [1.0, 1.0 / 3.0],
        ],
    }
    y = [10.0 * r[0] - 2.0 * r[1] for r in design["table"]]
    _, x_out, y_out = salib_inputs(design, None, y)
    assert len(x_out) == 6 and len(y_out) == 6
    res = analyze_morris(design, None, y)
    assert abs(res["mu_star"][0] - 10.0) < 1e-6
    assert abs(res["mu_star"][1] - 2.0) < 1e-6
    assert abs(res["mu"][0] - 10.0) < 1e-6
    assert abs(res["mu"][1] - (-2.0)) < 1e-6


def test_morris_helper_measures_linear_plus_interaction_effects() -> None:
    # Hand-computed elementary effects (Morris 1991, Technometrics 33: 161-174; mu* from
    # Campolongo, Cariboni and Saltelli 2007, Environmental Modelling and Software 22: 1509)
    # for y = 3*x1 - 2*x2 + 5*x1*x2 on the two trajectories below, with p = 4 levels so
    # delta = p / (2 (p - 1)) = 2/3. The x1 effects are 3 and 14/3, so mu = mu* = 23/6. The
    # x2 effects are -2 + 5*x1: 4/3 (at x1 = 2/3) and -1/3 (at x1 = 1/3), so mu = 1/2 but
    # mu* = 5/6, which tells signed from absolute. Each pair of effects differs by 5/3, so
    # both sample standard deviations (ddof = 1) are 5/(3*sqrt(2)): the spread comes from the
    # interaction.
    design = {
        "method": "morris",
        "samples": 2,
        "levels": 4,
        "ranges": [
            {"name": "x1", "min": 0.0, "max": 1.0},
            {"name": "x2", "min": 0.0, "max": 1.0},
        ],
        "table": [
            [0.0, 0.0],
            [2.0 / 3.0, 0.0],
            [2.0 / 3.0, 2.0 / 3.0],
            [1.0 / 3.0, 1.0],
            [1.0 / 3.0, 1.0 / 3.0],
            [1.0, 1.0 / 3.0],
        ],
    }

    def function(row: list[float]) -> float:
        x1, x2 = row
        return 3.0 * x1 - 2.0 * x2 + 5.0 * x1 * x2

    res = analyze_morris(design, None, [function(row) for row in design["table"]])
    expected_sigma = 5.0 / (3.0 * math.sqrt(2.0))
    assert abs(res["mu"][0] - 23.0 / 6.0) < 1e-12
    assert abs(res["mu_star"][0] - 23.0 / 6.0) < 1e-12
    assert abs(res["mu"][1] - 1.0 / 2.0) < 1e-12
    assert abs(res["mu_star"][1] - 5.0 / 6.0) < 1e-12
    assert abs(res["sigma"][0] - expected_sigma) < 1e-12
    assert abs(res["sigma"][1] - expected_sigma) < 1e-12


# A Morris experiment that also sweeps a random-seed variable (1 to 5) runs each design row 5
# times, so the results have a multiple of the design's rows. Each row's runs are averaged,
# found from the run order and checked against each run's own values of the design's variables.
_MORRIS = {
    "method": "morris",
    "samples": 2,
    "levels": 4,
    "ranges": [
        {"name": "x1", "min": 0.0, "max": 1.0},
        {"name": "x2", "min": 0.0, "max": 1.0},
    ],
    "table": [
        [0.0, 0.0],
        [2.0 / 3.0, 0.0],
        [2.0 / 3.0, 2.0 / 3.0],
        [1.0 / 3.0, 1.0],
        [1.0 / 3.0, 1.0 / 3.0],
        [1.0, 1.0 / 3.0],
    ],
}


def _runs(order: list[tuple[int, int, int]], noise: dict[int, float]) -> list[dict[str, float]]:
    """Results rows as BehaviorSpace writes them: one final row per run, with the run's values
    of x1, x2 and random-seed. `order` is (design row, seed, repetition) in run order."""
    out = []
    for n, (i, seed, rep) in enumerate(order):
        x1, x2 = _MORRIS["table"][i]
        y = 10.0 * x1 - 2.0 * x2 + noise[seed] + 0.25 * rep
        out.append({"[run number]": n + 1, "[step]": 100, "x1": x1, "x2": x2, "random-seed": seed, "y": y})
        # An earlier step of the same run is ignored.
        out.append({"[run number]": n + 1, "[step]": 0, "x1": x1, "x2": x2, "random-seed": seed, "y": -999.0})
    return out


def _expected(seeds: list[int], reps: int, noise: dict[int, float]) -> list[float]:
    return [
        sum(10.0 * r[0] - 2.0 * r[1] + noise[s] + 0.25 * k for s in seeds for k in range(reps)) / (len(seeds) * reps)
        for r in _MORRIS["table"]
    ]


def test_morris_with_a_crossed_seed_variable_averages_each_rows_runs() -> None:
    seeds = [1, 2, 3, 4, 5]
    noise = {1: 0.5, 2: -1.0, 3: 2.0, 4: 0.0, 5: -0.25}
    rows = len(_MORRIS["table"])
    # Sequential order: each row's 5 seeds together (a 20-row table, 100 runs).
    sequential = [(i, s, 0) for i in range(rows) for s in seeds]
    _, x, y = salib_inputs(_MORRIS, _runs(sequential, noise), "y")
    assert len(x) == rows and len(y) == rows
    assert y == _expected(seeds, 1, noise)
    res = analyze_morris(_MORRIS, _runs(sequential, noise), "y")
    assert abs(res["mu_star"][0] - 10.0) < 1e-9
    assert abs(res["mu_star"][1] - 2.0) < 1e-9
    # With repetitions too, in either run order, without being told which.
    for reps in (1, 2, 3):
        seq = [(i, s, k) for i in range(rows) for s in seeds for k in range(reps)]
        alt = [(i, s, k) for k in range(reps) for i in range(rows) for s in seeds]
        for order, is_seq in ((seq, True), (alt, False)):
            want = _expected(seeds, reps, noise)
            got = salib_inputs(_MORRIS, _runs(order, noise), "y")[2]
            assert all(abs(a - b) < 1e-12 for a, b in zip(got, want)), (reps, is_seq)
            told = salib_inputs(_MORRIS, _runs(order, noise), "y", repetitions=reps, sequential=is_seq)[2]
            assert told == got


def test_repetitions_alone_are_averaged_as_before() -> None:
    """Repetitions without a crossed variable are averaged per design row."""
    noise = {1: 0.0}
    rows = len(_MORRIS["table"])
    seq = [(i, 1, k) for i in range(rows) for k in range(3)]
    run_y = [r["y"] for r in _runs(seq, noise) if r["[step]"] == 100]
    before = [sum(run_y[i * 3 : (i + 1) * 3]) / 3 for i in range(rows)]
    assert salib_inputs(_MORRIS, _runs(seq, noise), "y", repetitions=3)[2] == before
    alt = [(i, 1, k) for k in range(3) for i in range(rows)]
    run_y = [r["y"] for r in _runs(alt, noise) if r["[step]"] == 100]
    before = [sum(run_y[k * rows + i] for k in range(3)) / 3 for i in range(rows)]
    assert salib_inputs(_MORRIS, _runs(alt, noise), "y", repetitions=3, sequential=False)[2] == before
    # A plain list of values (no variables to check against) follows the stated order.
    assert salib_inputs(_MORRIS, None, run_y, repetitions=3, sequential=False)[2] == before


def test_results_of_another_design_are_refused() -> None:
    noise = {1: 0.0, 2: 0.0}
    rows = len(_MORRIS["table"])
    order = [(rows - 1 - i, s, 0) for i in range(rows) for s in (1, 2)]
    try:
        salib_inputs(_MORRIS, _runs(order, noise), "y")
    except ValueError as e:
        assert "don't match the design" in str(e)
    else:
        raise AssertionError("expected a ValueError")


if __name__ == "__main__":
    import sys
    from pathlib import Path
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))
    test_y2_sobol_ishigami_matches_analytical_indices()
    test_morris_helper_identifies_linear_effects()
    test_morris_with_a_crossed_seed_variable_averages_each_rows_runs()
    test_repetitions_alone_are_averaged_as_before()
    test_results_of_another_design_are_refused()
    print("Y2 analysis tests: 5 passed, 0 failed")


def test_morris_helper_with_one_trajectory_has_no_spread() -> None:
    # One trajectory gives one effect per variable, so a sample standard deviation
    # (ddof = 1) does not exist: the built-in calculation reports 0.0 and SALib reports NaN.
    design = {
        "method": "morris",
        "samples": 1,
        "levels": 4,
        "ranges": [
            {"name": "x1", "min": 0.0, "max": 1.0},
            {"name": "x2", "min": 0.0, "max": 1.0},
        ],
        "table": [[0.0, 0.0], [2.0 / 3.0, 0.0], [2.0 / 3.0, 2.0 / 3.0]],
    }
    values = [3.0 * x1 - 2.0 * x2 for x1, x2 in design["table"]]
    res = analyze_morris(design, None, values)
    assert abs(res["mu"][0] - 3.0) < 1e-12
    assert abs(res["mu"][1] + 2.0) < 1e-12
    assert abs(res["mu_star"][1] - 2.0) < 1e-12
    assert all(v == 0.0 or math.isnan(v) for v in res["sigma"])
