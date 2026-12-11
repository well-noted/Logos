"""Write data/weather/stations-daily.csv from the ECCC daily climate downloads (MSC GeoMet API): one
row per station and day, April 1 to August 31 of 1941 and 2021, with its dictionary.

    python -I prepare_stations.py <raw folder> <examples/heatwave-fires/data>
"""
import hashlib
import json
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from prepare_world import source_entries, toml_str, write_dict  # noqa: E402

LICENSE = ("ECCC Data Servers End-use Licence v2.1.1 (https://eccc-msc.github.io/open-data/licence/readme_en/): "
           "Data Source: Environment and Climate Change Canada")


def main():
    raw = pathlib.Path(sys.argv[1])
    out = pathlib.Path(sys.argv[2]) / "weather"
    out.mkdir(parents=True, exist_ok=True)
    manifest = json.loads((raw.parent / "manifest.json").read_text())
    keys = sorted(k for k in manifest if k.startswith("eccc-daily/"))
    lines = ["climate_id,station,latitude,longitude,elevation_m,date,max_temp_c,min_temp_c,mean_temp_c,total_precip_mm,max_temp_flag,total_precip_flag"]
    for k in keys:
        feats = json.loads((raw / k).read_text())["features"]
        for f in sorted(feats, key=lambda f: f["properties"]["LOCAL_DATE"]):
            p = f["properties"]
            lon, lat = f["geometry"]["coordinates"][:2]

            def v(x):
                return "" if x is None else str(x)
            lines.append(",".join([p["CLIMATE_IDENTIFIER"], '"' + p["STATION_NAME"] + '"', str(lat), str(lon),
                                   v(p.get("ELEVATION")), p["LOCAL_DATE"][:10], v(p["MAX_TEMPERATURE"]),
                                   v(p["MIN_TEMPERATURE"]), v(p["MEAN_TEMPERATURE"]), v(p["TOTAL_PRECIPITATION"]),
                                   v(p["MAX_TEMPERATURE_FLAG"]), v(p["TOTAL_PRECIPITATION_FLAG"])]))
    text = "\n".join(lines) + "\n"
    (out / "stations-daily.csv").write_bytes(text.encode("utf-8"))
    cols = [
        ("climate_id", "string", "", "ECCC climate identifier."),
        ("station", "string", "", "ECCC station name."),
        ("latitude", "number", "degree", "Station latitude (WGS 84 as served)."),
        ("longitude", "number", "degree", "Station longitude."),
        ("elevation_m", "number", "m", "Station elevation as served (empty if not given)."),
        ("date", "date", "", "Local date."),
        ("max_temp_c", "number", "degC", "Daily maximum temperature; empty where missing."),
        ("min_temp_c", "number", "degC", "Daily minimum temperature."),
        ("mean_temp_c", "number", "degC", "Daily mean temperature."),
        ("total_precip_mm", "number", "mm", "Daily total precipitation."),
        ("max_temp_flag", "string", "", "ECCC flag on the maximum (for example E estimated, M missing)."),
        ("total_precip_flag", "string", "", "ECCC flag on the precipitation (for example T trace)."),
    ]
    write_dict(out / "stations-daily.csv.dictionary.toml", {
        "description": ("ECCC daily climate observations, April 1 to August 31 of 1941 and 2021, for the stations "
                        "nearest the two windows: Vancouver (Harbour CS for both years; the airport as Vancouver Int'l A "
                        "1108447 in 1941 and Vancouver Intl A 1108395 in 2021), Lytton (Lytton 2 in 1941; Lytton RCS and "
                        "Lytton A in 2021; Lytton RCS burned with the village on June 30, 2021), Lillooet (1114620 in 1941, "
                        "1114619 in 2021) and Agassiz (CDA both years; RCS in 2021, since CDA has no 2021 maximum). For "
                        "checking ERA5 (claim H3), not a model input."),
        "source": "Environment and Climate Change Canada, daily climate observations (MSC GeoMet API, collection climate-daily)",
        "format": "csv",
        "crs": "WGS 84 longitude and latitude (EPSG:4326)",
        "units": "see columns",
        "license": LICENSE,
        "error": "Station observations as archived, with ECCC's quality flags; 1941 stations were read by observers once or twice a day; station moves between the two years are noted in the description.",
    }, {"by": "examples/heatwave-fires/tools/prepare_stations.py", "rows": len(lines) - 1,
        "output_sha256": hashlib.sha256(text.encode()).hexdigest()},
        source_entries(manifest, keys),
        columns=[{"name": n, "type": t, "unit": u, "description": d} if u else {"name": n, "type": t, "description": d}
                 for n, t, u, d in cols])
    print("rows", len(lines) - 1, "bytes", len(text))


if __name__ == "__main__":
    main()
