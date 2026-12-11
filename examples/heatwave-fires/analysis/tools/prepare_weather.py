"""Make the model's hourly weather from the ERA5 point time series (CDS dataset
reanalysis-era5-single-levels-timeseries, CSV, one file per grid point and year; fetch_era5.py).

For each world and year, data/weather/era5-<world>-<year>-hourly.csv: April 1 to August 31, one
row per UTC hour, the window's area-weighted mean of the bracketing ERA5 grid points. A point's
weight is the share of the world's patches whose center is nearest to it (great-circle distance
on the sphere, ties to the first point in the list). Relative humidity is computed from the mean
temperature and dewpoint with the saturation vapour pressure over water of the ECMWF IFS
documentation (Tetens: 611.21 exp(17.502 T / (T + 240.97)), T in degrees C).

    python -I prepare_weather.py <raw folder> <examples/heatwave-fires/data>
"""
import site

site.addsitedir(site.getusersitepackages())

import csv  # noqa: E402
import hashlib  # noqa: E402
import io  # noqa: E402
import json  # noqa: E402
import math  # noqa: E402
import pathlib  # noqa: E402
import sys  # noqa: E402
import zipfile  # noqa: E402

import numpy as np  # noqa: E402

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import utm  # noqa: E402
from fetch_era5 import POINTS  # noqa: E402
from prepare_world import CELL, WORLDS, envelope, source_entries, write_dict  # noqa: E402

LICENSE = ("CC BY 4.0 (Copernicus Climate Change Service): Hersbach, H. et al. (2023), ERA5 hourly time-series data on "
           "single levels from 1940 to present, Copernicus Climate Change Service (C3S) Climate Data Store; contains "
           "modified Copernicus Climate Change Service information 2026")


def read_point(path):
    with zipfile.ZipFile(path) as z:
        name = [n for n in z.namelist() if n.endswith(".csv")][0]
        rows = list(csv.DictReader(io.StringIO(z.read(name).decode("utf-8"))))
    return rows


def weights(world):
    env = envelope(WORLDS[world])
    w, h = int(round((env[1] - env[0]) / CELL)), int(round((env[3] - env[2]) / CELL))
    xs = env[0] + (np.arange(w) + 0.5) * CELL
    ys = env[3] - (np.arange(h) + 0.5) * CELL
    gx, gy = np.meshgrid(xs, ys)
    lat, lon = utm.inverse(gx.ravel(), gy.ravel(), 10)
    pts = POINTS[world]
    phi, lam = np.radians(lat), np.radians(lon)
    best = None
    dmin = None
    for k, (pla, plo) in enumerate(pts):
        p2, l2 = math.radians(pla), math.radians(plo)
        d = np.arccos(np.clip(np.sin(phi) * math.sin(p2) + np.cos(phi) * math.cos(p2) * np.cos(lam - l2), -1, 1))
        if best is None:
            best, dmin = np.zeros(d.shape, dtype=int), d
        else:
            closer = d < dmin
            best[closer] = k
            dmin = np.where(closer, d, dmin)
    counts = np.bincount(best, minlength=len(pts))
    return counts / counts.sum(), counts


def es(t_c):
    return 611.21 * math.exp(17.502 * t_c / (t_c + 240.97))


def main():
    raw = pathlib.Path(sys.argv[1])
    out = pathlib.Path(sys.argv[2]) / "weather"
    out.mkdir(parents=True, exist_ok=True)
    manifest = json.loads((raw.parent / "manifest.json").read_text())
    for world, pts in POINTS.items():
        wts, counts = weights(world)
        for year in ("1941", "2021"):
            series = []
            keys = []
            for (la, lo) in pts:
                key = f"era5-timeseries/era5-{la:.2f}-{lo:.2f}-{year}.zip"
                keys.append(key)
                series.append(read_point(raw / key))
            n = len(series[0])
            assert all(len(s) == n for s in series)
            lines = ["time_utc,temp_c,dewpoint_c,rh_pct,wind_u_kmh,wind_v_kmh,wind_kmh,precip_mm"]
            for i in range(n):
                t = series[0][i]["valid_time"]
                assert all(s[i]["valid_time"] == t for s in series)
                tm = sum(wt * float(s[i]["t2m"]) for wt, s in zip(wts, series)) - 273.15
                dm = sum(wt * float(s[i]["d2m"]) for wt, s in zip(wts, series)) - 273.15
                um = sum(wt * float(s[i]["u10"]) for wt, s in zip(wts, series)) * 3.6
                vm = sum(wt * float(s[i]["v10"]) for wt, s in zip(wts, series)) * 3.6
                pm = sum(wt * float(s[i]["tp"]) for wt, s in zip(wts, series)) * 1000.0
                rh = min(100.0, 100.0 * es(dm) / es(tm))
                lines.append(f"{t},{tm:.3f},{dm:.3f},{rh:.2f},{um:.3f},{vm:.3f},{math.hypot(um, vm):.3f},{max(pm, 0.0):.4f}")
            text = "\n".join(lines) + "\n"
            name = f"era5-{world}-{year}-hourly.csv"
            (out / name).write_bytes(text.encode("utf-8"))
            wdesc = ", ".join(f"({la}, {lo}) {c} patches" for (la, lo), c in zip(pts, counts))
            write_dict(out / f"{name}.dictionary.toml", {
                "description": (f"Hourly weather of the {world} window, {year}-04-01 to {year}-08-31 (UTC hours), from ERA5: "
                                "the area-weighted mean of the bracketing 0.25-degree grid points, each weighted by the "
                                f"patches nearest to it: {wdesc}. Route: the CDS point time-series dataset as CSV (the "
                                "gridded dataset's NetCDF4 could not be read with what is installed). Precipitation is the "
                                "hour's total ending at the time given. Relative humidity is from the mean temperature and "
                                "dewpoint (Tetens over water, ECMWF IFS constants), capped at 100."),
                "source": "ERA5 hourly time-series data on single levels from 1940 to present (reanalysis-era5-single-levels-timeseries), Copernicus Climate Change Service",
                "format": "csv",
                "crs": "WGS 84 grid points (0.25 degree); the window is the world's UTM 10N envelope",
                "units": "see columns",
                "license": LICENSE,
                "error": ("A reanalysis, not observations: about 31 km resolution, so no valley winds or ridge gusts. "
                          "In 1941 far fewer observations were assimilated than in 2021 (claim H3 compares it with "
                          "stations). The point series are ERA5's nearest grid point to each requested location."),
            }, {"by": "examples/heatwave-fires/tools/prepare_weather.py", "rows": n,
                "weighting": "share of the world's 100 m patches nearest each grid point",
                "output_sha256": hashlib.sha256(text.encode()).hexdigest()},
                source_entries(manifest, keys), columns=[
                    {"name": "time_utc", "type": "datetime", "description": "Hour, UTC (local standard time is UTC - 8)."},
                    {"name": "temp_c", "type": "number", "unit": "degC", "description": "2 m temperature."},
                    {"name": "dewpoint_c", "type": "number", "unit": "degC", "description": "2 m dewpoint."},
                    {"name": "rh_pct", "type": "number", "unit": "%", "description": "Relative humidity, from temp_c and dewpoint_c."},
                    {"name": "wind_u_kmh", "type": "number", "unit": "km/h", "description": "10 m wind toward the east."},
                    {"name": "wind_v_kmh", "type": "number", "unit": "km/h", "description": "10 m wind toward the north."},
                    {"name": "wind_kmh", "type": "number", "unit": "km/h", "description": "10 m wind speed of the mean vector."},
                    {"name": "precip_mm", "type": "number", "unit": "mm", "description": "Total precipitation in the hour ending at time_utc."},
                ])
            print(world, year, n, "rows")


if __name__ == "__main__":
    main()
