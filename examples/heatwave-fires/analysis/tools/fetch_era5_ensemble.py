"""Fetch ERA5's ten-member ensemble (the reanalysis' own uncertainty estimate: 0.5 degrees, 3-hourly) for the
two windows from the Copernicus Climate Data Store (CC BY 4.0). Needs the cdsapi package and the user's own
CDS key in ~/.cdsapirc, which this script never reads or prints.

    python fetch_era5_ensemble.py <raw folder>            temperature and rain, July 1941 and June 2021 (default)
    python fetch_era5_ensemble.py <raw folder> --full     all five variables, April to August of both years

The default is what the drafted claim H7e's input description needs (ensemble_inputs.py): the day-0 maximum
temperature and the H1 rain windows. --full is what the claim's runs would need (the model's five weather
variables from April 1, for the fire-weather spin-up); it is for after the claim is fixed.

Files land in <raw folder>/era5-ensemble/, one request per year and month, as "netcdf_legacy" (NetCDF3, which
scipy reads; the plain "netcdf" is NetCDF4/HDF5, which nothing here reads). The box covers both windows with a
margin: 49.0 to 50.75 N, 123.75 to 120.5 W. The dataset's queue allows only a few requests at once and rejects the
rest, so the requests go one after another (a 1941 request can wait about an hour in the queue).
"""
import pathlib
import sys

import cdsapi

FIVE = ["2m_temperature", "2m_dewpoint_temperature", "10m_u_component_of_wind",
        "10m_v_component_of_wind", "total_precipitation"]
TWO = ["2m_temperature", "total_precipitation"]
AREA = [50.75, -123.75, 49.0, -120.5]
MONTHS = {"04": 30, "05": 31, "06": 30, "07": 31, "08": 31}


def main():
    out = pathlib.Path(sys.argv[1]) / "era5-ensemble"
    out.mkdir(parents=True, exist_ok=True)
    full = "--full" in sys.argv
    wanted = [(y, m) for y in ("1941", "2021") for m in MONTHS] if full else [("1941", "07"), ("2021", "06")]
    client = cdsapi.Client(quiet=True)
    for year, month in wanted:
        target = out / (f"era5-ens-{year}-{month}.nc" if full else f"era5-ens-tp-t2m-{year}-{month}.nc")
        if target.exists():
            continue
        client.retrieve("reanalysis-era5-single-levels", {
            "product_type": ["ensemble_members"],
            "variable": FIVE if full else TWO,
            "year": [year],
            "month": [month],
            "day": [f"{d:02d}" for d in range(1, MONTHS[month] + 1)],
            "time": [f"{h:02d}:00" for h in range(0, 24, 3)],
            "area": AREA,
            "data_format": "netcdf_legacy",
        }, str(target))
        print("fetched", target.name, target.stat().st_size, flush=True)


if __name__ == "__main__":
    main()
