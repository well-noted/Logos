"""Record the ERA5 point files in <raw folder>/../manifest.json (fetch_era5.py leaves that to this
script, since a CDS request has no fixed URL): the request, the file's time, size and SHA-256.

    python -I record_era5.py <raw folder>
"""
import datetime
import hashlib
import json
import pathlib
import re
import sys

LICENSE = "CC BY 4.0 (CDS catalogue record of reanalysis-era5-single-levels-timeseries, checked 2026-11-16)"


def _entry(f, url, lic):
    b = f.read_bytes()
    return {"url": url, "retrieved": datetime.datetime.fromtimestamp(f.stat().st_mtime, datetime.timezone.utc).isoformat(timespec="seconds"),
            "bytes": len(b), "sha256": hashlib.sha256(b).hexdigest(), "license": lic}


def main():
    raw = pathlib.Path(sys.argv[1])
    mpath = raw.parent / "manifest.json"
    manifest = json.loads(mpath.read_text())
    for f in sorted((raw / "era5-timeseries").glob("era5-*.zip")):
        _, lat, rest = f.name.split("-", 2)
        lon, year = "-" + rest.split("-")[1], rest.split("-")[2].split(".")[0]
        b = f.read_bytes()
        manifest[f"era5-timeseries/{f.name}"] = {
            "url": ("cds.climate.copernicus.eu reanalysis-era5-single-levels-timeseries {variable: [2m_temperature, "
                    "2m_dewpoint_temperature, 10m_u_component_of_wind, 10m_v_component_of_wind, total_precipitation], "
                    f"location: {{longitude: {float(lon)}, latitude: {float(lat)}}}, date: [{year}-04-01/{year}-08-31], "
                    "data_format: csv}"),
            "retrieved": datetime.datetime.fromtimestamp(f.stat().st_mtime, datetime.timezone.utc).isoformat(timespec="seconds"),
            "bytes": len(b),
            "sha256": hashlib.sha256(b).hexdigest(),
            "license": LICENSE,
        }
    # the ensemble (fetch_era5_ensemble.py) and the orography field (H3c), when fetched
    cdsl = "CC BY 4.0 (CDS catalogue record of reanalysis-era5-single-levels, checked 2026-11-16)"
    area = "area: [50.75, -123.75, 49.0, -120.5], data_format: netcdf_legacy}"
    for f in sorted((raw / "era5-ensemble").glob("era5-ens-*.nc")) if (raw / "era5-ensemble").is_dir() else []:
        year, month = re.search(r"-(\d{4})-(\d{2}(?:-\d{2})?)$", f.stem).groups()
        month = month.replace("-", ", ")
        two = "-tp-t2m-" in f.name
        manifest[f"era5-ensemble/{f.name}"] = _entry(f, "cds.climate.copernicus.eu reanalysis-era5-single-levels {product_type: [ensemble_members], "
            ("variable: [2m_temperature, total_precipitation], " if two else "variable: [2m_temperature, 2m_dewpoint_temperature, 10m_u_component_of_wind, 10m_v_component_of_wind, total_precipitation], ")
            + f"year: [{year}], month: [{month}], all days, time: 00:00 to 21:00 every 3 h, " + area, cdsl)
    for f in sorted((raw / "era5-orography").glob("*.nc")) if (raw / "era5-orography").is_dir() else []:
        manifest[f"era5-orography/{f.name}"] = _entry(f, "cds.climate.copernicus.eu reanalysis-era5-single-levels {product_type: [reanalysis], "
            "variable: [geopotential, land_sea_mask], date: 2021-06-29 00:00, " + area, cdsl)
    mpath.write_text(json.dumps(manifest, indent=1, sort_keys=True))
    print(len([k for k in manifest if k.startswith("era5-")]), "ERA5 files recorded")


if __name__ == "__main__":
    main()
