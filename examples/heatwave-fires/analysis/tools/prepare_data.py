"""Copy the saved run tables and the weather files the notebook reads into analysis/data/ and write the
data dictionaries. Run once from the repository root:  python -I examples/heatwave-fires/analysis/tools/prepare_data.py
The run tables are copied unchanged except for the second line, where the local path of the model is
replaced by its path in the repository."""
import pathlib
import shutil

here = pathlib.Path(__file__).resolve().parents[1]
ex = here.parent
runs = ex.parents[1] / "research" / "heatwave-fires" / "runs"
data = here / "data"
(data / "weather").mkdir(parents=True, exist_ok=True)
MODEL = "examples/heatwave-fires/heatwave-fires.nlogox"

RUNS = {
    "h6-1941": "North Shore, the 22 starts of 1941 under 1941 weather (ERA5), design's day 0. Claim set H6.",
    "h7-2021": "The same 22 starts under 2021 weather (ERA5), design's day 0. Claim set H7.",
    "h7b-1941": "1941 weather, each window's own hottest day as day 0 (July 17, 1941). Follow-up H7b.",
    "h7b-2021": "2021 weather, each window's own hottest day as day 0 (June 28, 2021). Follow-up H7b.",
    "h7c-1941": "1941 weather with temperatures and rain from the Vancouver airport's daily records. Follow-up H7c.",
    "h7c-2021": "2021 weather with temperatures and rain from the Vancouver airport's daily records. Follow-up H7c.",
    "h8-1941-then-2021": "The splice: 1941 weather up to day 0, then 2021. Claim set H8.",
    "h8-2021-then-1941": "The splice: 2021 weather up to day 0, then 1941. Claim set H8.",
    "h11-supp-1941": "1941 weather with initial attack switched on (`suppression?` true; attack after 4 hours, catch up to 4 ha). Claim set H11.",
    "h11-supp-2021": "2021 weather with initial attack switched on. Claim set H11.",
    "h5b-lytton": "Lytton, the 2021 fire's start moved 300 m to ground that can burn, 2021 weather, 2026 fuel grid. Claim set H5b.",
}
COLS = {
    "[run number]": "Run index within the experiment", "place": "Which world (North Shore or Lytton)", "background": "What the view showed (not used by the numbers)",
    "code-13-burns?": "Whether FBP fuel code 13 burns (true)", "grass-curing": "Grass curing, percent (an assumption, 80)",
    "weather": "Which summer's weather the run used, or a splice", "ignitions": "Where the fires started",
    "lightning-count": "Number of lightning starts (22 on the North Shore)", "hold-ffmc": "A fire holds if the FFMC of its start hour is at least this (80)",
    "suppression?": "Whether initial attack was on", "attack-hours": "Hours after the start when crews arrive (4, an assumption)",
    "catch-ha": "Largest fire crews can catch, in hectares (4, an assumption)", "neighborhood": "Directions the spread steps along (16)",
    "no-slope?": "Take-apart switch: ignore slope (false)", "no-wind?": "Take-apart switch: ignore wind (false)",
    "no-drought-memory?": "Take-apart switch: ignore drought memory (false)", "seed": "Random seed (1 to 20); only the place of the lightning is random",
    "[step]": "Hourly ticks run (360 = day -2 00:00 to the end of day +12, local standard time)", "rng-probe": "Three draws from the random generator at the end, to compare runs exactly",
    "burned-ha": "Total burned area in hectares (patches settled by the end)", "held-count": "Fires that held (start-hour FFMC at least hold-ffmc)",
    "caught-count": "Fires crews caught", "largest-fire-ha": "Largest fire, hectares", "median-fire-ha": "Median fire size, hectares",
    "stopped-share": "Share of held fires that gained no patch between day +5 00:00 and day +6 00:00",
    "fire-sizes": "List of each fire's size in hectares", "grid-digest": "[count, sum, weighted sum] of the arrival times: a check that two runs are identical",
    "bui-branch-hours": "Hours the buildup index used the DMC > 0.4 DC branch (0)",
    "lytton-metrics": "Lytton runs only: [burned ha, mapped perimeter ha, burned inside the perimeter ha, Sorensen overlap, hours until the village is reached (-1: never), share of the perimeter that cannot burn, meters the start moved]",
    "day-0": "Which day is day 0: the design's (1941-07-16 and 2021-06-29) or each window's own hottest day",
    "weather-source": "Where temperatures and rain came from: ERA5 or the Vancouver airport's daily records (shape through the day, humidity and wind stay ERA5's)",
    "max fwi-1941": "Highest Fire Weather Index in the run's 1941 weather", "max fwi-2021": "Highest Fire Weather Index in the run's 2021 weather",
}

for name, what in RUNS.items():
    lines = (runs / f"{name}.csv").read_text(encoding="utf-8").splitlines(keepends=True)
    lines[1] = f'"{MODEL}"\n'
    (data / f"{name}.csv").write_text("".join(lines), encoding="utf-8", newline="")
    hdr = next(l for l in lines if l.startswith('"[run number]"'))
    cols = [c.strip('"') for c in hdr.strip().split('","')]
    cols = [c.strip('"') for c in cols]
    out = [f"# Data dictionary for {name}.csv", f'name = "{name}.csv"', f'what = "{what}"',
           'source = "Headless BehaviorSpace runs of heatwave-fires.nlogox in NetLogo 7.0.4 (run 2026-11-15 and 2026-11-16), one run per seed, seeds 1 to 20 (Lytton: one deterministic run)."',
           f'made_by = "tools/run_claims.py; copied from the run records with only the model path on line 2 shortened"',
           'license = "GPL-3.0-or-later, same as the model (Copyright 2026 Thomas Tuoti). The runs read ERA5 weather (CC BY 4.0, Copernicus Climate Change Service), the Copernicus GLO-30 elevation, the 2026 national fuel grid of Natural Resources Canada and other inputs credited in the model\'s Info; this table holds only run results."',
           'error = "Simulation output, not a measurement: one run per seed (seeds 1 to 20), and only the place of the lightning is random, so the same seed and settings give the same numbers; Lytton is one deterministic run. The uncertainty of the inputs is stated in the dictionaries of the input data."',
           'credit = "Contains modified Copernicus Climate Change Service information 2026. Fuel grid: Natural Resources Canada, 2026 national FBP fuel grid (the 2014b grid is internal-use and none of its results are in this file)."',
           'format = "NetLogo BehaviorSpace table, version 2.0: six header lines, then a quoted CSV table whose header row starts with [run number]."',
           "", "[columns]"]
    for c in cols:
        out.append(f'"{c}" = "{COLS[c]}"')
    (data / f"{name}.csv.dictionary.toml").write_text("\n".join(out) + "\n", encoding="utf-8", newline="")
    print("wrote", name)

for f in ("era5-north-shore-1941-hourly", "era5-north-shore-2021-hourly", "era5-lytton-2021-hourly", "stations-daily"):
    shutil.copyfile(ex / "data" / "weather" / f"{f}.csv", data / "weather" / f"{f}.csv")
    shutil.copyfile(ex / "data" / "weather" / f"{f}.csv.dictionary.toml", data / "weather" / f"{f}.csv.dictionary.toml")
print("weather copied")
