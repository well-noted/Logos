"""Write data/weather/stations-<world>-<year>-hourly.csv, the station-driven weather of claim H7c,
from the ERA5 hourly files and the ECCC daily records.

Per local standard day (UTC - 8):
- temperature: ERA5's hourly temperature rescaled linearly so its minimum and maximum are the station's;
- dewpoint: ERA5's, capped at the new temperature; relative humidity recomputed (Tetens, ECMWF IFS constants);
- rain: the station's daily total, shared over the day's hours in proportion to ERA5's rain (evenly if none);
- wind: ERA5's, unchanged.
A missing station value leaves that day's ERA5 values for that variable.

    python -I prepare_station_weather.py <raw folder> <examples/heatwave-fires/data>
"""
import csv
import datetime as dt
import hashlib
import json
import math
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from prepare_world import source_entries, write_dict  # noqa: E402

STATIONS = {  # world -> year -> (climate id, name)
    "north-shore": {"1941": ("1108447", "VANCOUVER INT'L A"), "2021": ("1108395", "VANCOUVER INTL A")},
    "lytton": {"1941": ("1114745", "LYTTON 2"), "2021": ("1114746", "LYTTON RCS")},
}
LICENSE = ("ECCC Data Servers End-use Licence v2.1.1 (https://eccc-msc.github.io/open-data/licence/readme_en/), "
           "'Data Source: Environment and Climate Change Canada'; and CC BY 4.0 for the ERA5 parts "
           "(Contains modified Copernicus Climate Change Service information)")


def es(t_c):
    return 611.21 * math.exp(17.502 * t_c / (t_c + 240.97))


def local_day(t_utc):
    return (dt.datetime.strptime(t_utc, "%Y-%m-%d %H:%M:%S") - dt.timedelta(hours=8)).date().isoformat()


def main():
    raw = pathlib.Path(sys.argv[1])
    data = pathlib.Path(sys.argv[2])
    out = data / "weather"
    manifest = json.loads((raw.parent / "manifest.json").read_text())
    for world, years in STATIONS.items():
        for year, (cid, sname) in years.items():
            era_name = f"era5-{world}-{year}-hourly.csv"
            rows = list(csv.DictReader(open(out / era_name, encoding="utf-8", newline="")))
            key = f"eccc-daily/{cid}-{year}.json"
            feats = json.loads((raw / key).read_text())["features"]
            st = {f["properties"]["LOCAL_DATE"][:10]: f["properties"] for f in feats}
            days = {}
            for i, r in enumerate(rows):
                days.setdefault(local_day(r["time_utc"]), []).append(i)
            miss_t = miss_p = 0
            new = [dict(r) for r in rows]
            for day, idx in days.items():
                p = st.get(day, {})
                tx, tn, pr = p.get("MAX_TEMPERATURE"), p.get("MIN_TEMPERATURE"), p.get("TOTAL_PRECIPITATION")
                if tx is not None and tn is not None:
                    te = [float(rows[i]["temp_c"]) for i in idx]
                    lo, hi = min(te), max(te)
                    for i, t in zip(idx, te):
                        t2 = (tn + tx) / 2 if hi == lo else tn + (t - lo) * (tx - tn) / (hi - lo)
                        d2 = min(float(rows[i]["dewpoint_c"]), t2)
                        new[i]["temp_c"] = f"{t2:.3f}"
                        new[i]["dewpoint_c"] = f"{d2:.3f}"
                        new[i]["rh_pct"] = f"{min(100.0, 100.0 * es(d2) / es(t2)):.2f}"
                else:
                    miss_t += 1
                if pr is not None:
                    er = [float(rows[i]["precip_mm"]) for i in idx]
                    s = sum(er)
                    for i, e in zip(idx, er):
                        new[i]["precip_mm"] = f"{(pr * e / s if s > 0 else pr / len(idx)):.4f}"
                else:
                    miss_p += 1
            cols = list(rows[0].keys())
            text = ",".join(cols) + "\n" + "".join(",".join(r[c] for c in cols) + "\n" for r in new)
            name = f"stations-{world}-{year}-hourly.csv"
            (out / name).write_bytes(text.encode("utf-8"))
            write_dict(out / f"{name}.dictionary.toml", {
                "description": (f"Hourly weather of the {world} window, {year}-04-01 to {year}-08-31 (UTC hours), driven by "
                                f"the daily record of ECCC station {cid} ({sname}) for claim H7c. Per local standard day "
                                "(UTC - 8): ERA5's hourly temperature rescaled linearly to the station's minimum and "
                                "maximum; ERA5's dewpoint capped at that temperature, relative humidity recomputed "
                                "(Tetens over water, ECMWF IFS constants, capped at 100); the station's daily precipitation "
                                "shared over the hours in proportion to ERA5's hourly rain that day (evenly if ERA5 had none); "
                                f"ERA5's wind unchanged. {era_name} is the ERA5 file used."),
                "source": ("Environment and Climate Change Canada daily climate records (MSC GeoMet API), with ERA5 hourly "
                           "time series (Copernicus Climate Change Service)"),
                "format": "csv",
                "crs": "a station point (temperature and rain) and ERA5's window mean (shape, dewpoint, wind)",
                "units": "see columns",
                "license": LICENSE,
                "error": (f"A station's day stands for the whole window. Days missing at the station keep ERA5's values: "
                          f"temperature on {miss_t} days, precipitation on {miss_p} days. The hourly shapes, humidity and "
                          "wind are ERA5's, so this is not an independent weather series."),
            }, {"by": "examples/heatwave-fires/tools/prepare_station_weather.py", "rows": len(new),
                "station": cid, "days_missing_temperature": miss_t, "days_missing_precipitation": miss_p,
                "era5_input_sha256": hashlib.sha256((out / era_name).read_bytes()).hexdigest(),
                "output_sha256": hashlib.sha256(text.encode()).hexdigest()},
                source_entries(manifest, [key]), columns=[
                    {"name": "time_utc", "type": "datetime", "description": "Hour, UTC (local standard time is UTC - 8)."},
                    {"name": "temp_c", "type": "number", "unit": "degC", "description": "Temperature, station-scaled."},
                    {"name": "dewpoint_c", "type": "number", "unit": "degC", "description": "ERA5 dewpoint, capped at temp_c."},
                    {"name": "rh_pct", "type": "number", "unit": "%", "description": "Relative humidity from temp_c and dewpoint_c."},
                    {"name": "wind_u_kmh", "type": "number", "unit": "km/h", "description": "ERA5 10 m wind, eastward."},
                    {"name": "wind_v_kmh", "type": "number", "unit": "km/h", "description": "ERA5 10 m wind, northward."},
                    {"name": "wind_kmh", "type": "number", "unit": "km/h", "description": "ERA5 10 m wind speed."},
                    {"name": "precip_mm", "type": "number", "unit": "mm", "description": "Station daily precipitation, shared over the hours."},
                ])
            print(name, len(new), "missing T days", miss_t, "missing P days", miss_p)


if __name__ == "__main__":
    main()
